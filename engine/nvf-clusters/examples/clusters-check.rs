//! Clusters against an ordinary bottom level structure on this machine's GPU: the same moving triangles
//! built both ways, the GPU's time for each, the memory, and whether rays meet the same things.
//!
//! `cargo run --release -p nvf-clusters --example clusters-check -- [--adapter <name part>] [--validation]`
//!
//! Short on purpose: a few seconds, far less than a game asks of the GPU. Exit code 0: measured and equal;
//! 1: a difference or an error; 2: no such adapter.

use nvf_clusters::{address, ask, clusters_of, counts, install, support, Layout, FLAGS};
use std::future::Future;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, Waker};
use wgpu::hal::api::Vulkan;

const MOST: u32 = 200_000;
const COUNTS: [u32; 4] = [8_000, 30_000, 100_000, MOST];
const BUILDS: usize = 120;
const SIDE: u32 = 512;
const TRACES: u32 = 8;
const SHADER: &str = r"
enable wgpu_ray_query;
@group(0) @binding(0) var scene: acceleration_structure;
@group(0) @binding(1) var<storage, read_write> hits: array<f32>;
@compute @workgroup_size(8, 8)
fn trace(@builtin(global_invocation_id) id: vec3<u32>) {
    // From a lamp in the middle of the ring, all around.
    let a = (f32(id.x) + 0.5) / 512.0 * 6.2831853;
    let z = (f32(id.y) + 0.5) / 512.0 * 1.6 - 1.1;
    let dir = normalize(vec3(cos(a), sin(a), z));
    var rq: ray_query;
    rayQueryInitialize(&rq, scene, RayDesc(RAY_FLAG_NONE, 0xffu, 0.0, 1e5, vec3(0.0, 0.0, 90.0), dir));
    while rayQueryProceed(&rq) {}
    let hit = rayQueryGetCommittedIntersection(&rq);
    hits[id.y * 512u + id.x] = select(hit.t, -1.0, hit.kind == RAY_QUERY_INTERSECTION_NONE);
}";

fn block_on<T>(future: impl Future<Output = T>) -> T {
    let mut future = std::pin::pin!(future);
    let mut context = Context::from_waker(Waker::noop());
    loop {
        match future.as_mut().poll(&mut context) {
            Poll::Ready(out) => return out,
            Poll::Pending => std::thread::yield_now(),
        }
    }
}

/// People-sized bumpy bodies in a ring, in the order a mesh's strips lie in, swaying with `t`.
fn bodies(triangles: u32, t: f32) -> Vec<f32> {
    let (round, high) = (50u32, 80u32);
    let each = 2 * round * high;
    let mut out = Vec::with_capacity(9 * triangles as usize);
    for i in 0..triangles {
        let (body, tri) = (i / each, i % each);
        let turn = body as f32 * 0.7;
        let far = 120.0 + 45.0 * (body % 5) as f32;
        let (row, column, upper) = (tri / 2 / round, tri / 2 % round, tri % 2 == 1);
        let corners = if upper { [(0, 1), (1, 0), (1, 1)] } else { [(0, 0), (1, 0), (0, 1)] };
        for (dx, dy) in corners {
            let (a, h) = ((column + dx) as f32 / round as f32 * std::f32::consts::TAU, (row + dy) as f32 / high as f32);
            let wide = 14.0 * (h * std::f32::consts::PI).sin().max(0.05) * (1.0 + 0.15 * (5.0 * a + 9.0 * h).sin());
            let sway = 6.0 * h * (t + body as f32).sin();
            out.extend([far * turn.cos() + wide * a.cos() + sway, far * turn.sin() + wide * a.sin(), 128.0 * h]);
        }
    }
    out
}

fn bytes(v: &[f32]) -> Vec<u8> {
    v.iter().flat_map(|f| f.to_le_bytes()).collect()
}

struct Gpu {
    device: wgpu::Device,
    queue: wgpu::Queue,
    set: wgpu::QuerySet,
    resolve: wgpu::Buffer,
    errors: Arc<Mutex<Vec<String>>>,
}

impl Gpu {
    /// The bytes of `buffer` read back.
    fn read(&self, buffer: &wgpu::Buffer) -> Result<Vec<u8>, String> {
        let back = self.device.create_buffer(&wgpu::BufferDescriptor { label: Some("back"), size: buffer.size(), usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let mut encoder = self.device.create_command_encoder(&Default::default());
        encoder.copy_buffer_to_buffer(buffer, 0, &back, 0, buffer.size());
        self.queue.submit([encoder.finish()]);
        let said = Arc::new(Mutex::new(None));
        let set = said.clone();
        back.slice(..).map_async(wgpu::MapMode::Read, move |r| *set.lock().unwrap() = Some(r));
        self.device.poll(wgpu::PollType::wait_indefinitely()).map_err(|e| e.to_string())?;
        said.lock().unwrap().take().ok_or("no answer")?.map_err(|e| e.to_string())?;
        let out = back.slice(..).get_mapped_range().map_err(|e| e.to_string())?.to_vec();
        Ok(out)
    }

    /// The GPU's milliseconds of what `record` puts between two timestamps.
    fn timed(&self, record: impl FnOnce(&mut wgpu::CommandEncoder)) -> Result<f64, String> {
        let mut encoder = self.device.create_command_encoder(&Default::default());
        encoder.write_timestamp(&self.set, 0);
        record(&mut encoder);
        encoder.write_timestamp(&self.set, 1);
        encoder.resolve_query_set(&self.set, 0..2, &self.resolve, 0);
        self.queue.submit([encoder.finish()]);
        let b = self.read(&self.resolve)?;
        let at = |i: usize| u64::from_le_bytes(b[8 * i..8 * i + 8].try_into().expect("eight bytes"));
        Ok(at(1).saturating_sub(at(0)) as f64 * f64::from(self.queue.get_timestamp_period()) / 1e6)
    }

    fn sound(&self) -> Result<(), String> {
        let errors = self.errors.lock().map_err(|_| "the errors' lock")?;
        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors.join("; "))
        }
    }
}

fn middle(mut v: Vec<f64>) -> (f64, f64) {
    v.sort_by(f64::total_cmp);
    (v[v.len() / 2], v[v.len() * 95 / 100])
}

fn run(adapter: &wgpu::Adapter) -> Result<(), String> {
    let info = adapter.get_info();
    println!("{} ({:?}, driver {})", info.name, info.device_type, info.driver_info);
    let features = wgpu::Features::EXPERIMENTAL_RAY_QUERY | wgpu::Features::TIMESTAMP_QUERY | wgpu::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS;
    if !adapter.features().contains(features) {
        return Err("no ray queries or timestamps".into());
    }
    let most = adapter.limits();
    let limits = wgpu::Limits { max_buffer_size: most.max_buffer_size, max_storage_buffer_binding_size: most.max_storage_buffer_binding_size, ..wgpu::Limits::default().using_acceleration_structure_values(most) };
    let descriptor = wgpu::DeviceDescriptor {
        label: Some("clusters-check"),
        required_features: features,
        required_limits: limits.clone(),
        // SAFETY: ray queries are used as documented; the check is a program of its own.
        experimental_features: unsafe { wgpu::ExperimentalFeatures::enabled() },
        ..Default::default()
    };
    // SAFETY: the handle is borrowed to make one device of this adapter with the features asked of it.
    let (clusters, (device, queue)) = unsafe {
        let hal = adapter.as_hal::<Vulkan>().ok_or("not Vulkan")?;
        let clusters = support(&hal);
        let open = hal.open_with_callback(features, &limits, &wgpu::MemoryHints::Performance, Some(Box::new(|mut args| _ = ask(&mut args, &hal)))).map_err(|e| e.to_string())?;
        (clusters, adapter.create_device_from_hal::<Vulkan>(open, &descriptor).map_err(|e| e.to_string())?)
    };
    let clusters = clusters?;
    println!("clusters: {clusters:?}");
    let errors = Arc::new(Mutex::new(Vec::new()));
    let note = errors.clone();
    device.on_uncaptured_error(Arc::new(move |e: wgpu::Error| note.lock().unwrap().push(e.to_string())));
    install(&device, clusters, MOST)?;
    let set = device.create_query_set(&wgpu::QuerySetDescriptor { label: None, ty: wgpu::QueryType::Timestamp, count: 2 });
    let resolve = device.create_buffer(&wgpu::BufferDescriptor { label: None, size: 16, usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC, mapped_at_creation: false });
    let gpu = Gpu { device, queue, set, resolve, errors };
    let device = &gpu.device;
    let layout = Layout::new(MOST);
    let corners = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("corners"),
        size: layout.bytes(),
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::BLAS_INPUT | wgpu::BufferUsages::INDIRECT | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let base = address(device, &corners).ok_or("no address")?;
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: None, source: wgpu::ShaderSource::Wgsl(SHADER.into()) });
    let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor { label: None, layout: None, module: &module, entry_point: Some("trace"), compilation_options: Default::default(), cache: None });
    let hits = device.create_buffer(&wgpu::BufferDescriptor { label: None, size: u64::from(4 * SIDE * SIDE), usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC, mapped_at_creation: false });
    let size = |triangles: u32| wgpu::BlasTriangleGeometrySizeDescriptor { vertex_format: wgpu::VertexFormat::Float32x3, vertex_count: 3 * triangles, index_format: None, index_count: None, flags: wgpu::AccelerationStructureGeometryFlags::OPAQUE };
    let mut arms = Vec::new();
    for (name, flags) in [("ordinary", wgpu::AccelerationStructureFlags::PREFER_FAST_BUILD), ("clusters", FLAGS)] {
        let blas = device.create_blas(&wgpu::CreateBlasDescriptor { label: Some(name), flags, update_mode: wgpu::AccelerationStructureUpdateMode::Build }, wgpu::BlasGeometrySizeDescriptors::Triangles { descriptors: vec![size(MOST)] });
        let mut tlas = device.create_tlas(&wgpu::CreateTlasDescriptor { label: Some(name), max_instances: 1, flags: wgpu::AccelerationStructureFlags::PREFER_FAST_TRACE, update_mode: wgpu::AccelerationStructureUpdateMode::Build });
        tlas[0] = Some(wgpu::TlasInstance::new(&blas, [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0], 0, 0xff));
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout: &pipeline.get_bind_group_layout(0), entries: &[wgpu::BindGroupEntry { binding: 0, resource: tlas.as_binding() }, wgpu::BindGroupEntry { binding: 1, resource: hits.as_entire_binding() }] });
        arms.push((name, blas, tlas, group));
    }
    let structure = arms[1].1.handle().ok_or("no handle")?;
    for (at, bytes) in layout.fixed(base, structure) {
        gpu.queue.write_buffer(&corners, at, &bytes);
    }
    gpu.sound()?;
    let (mut wrong, mut asked) = (Vec::new(), 0);
    println!("triangles clusters |  build ms, middle (95 %): ordinary, clusters | {TRACES} x {SIDE}x{SIDE} rays ms: ordinary, clusters | rays that differ");
    for n in COUNTS {
        let poses: Vec<Vec<u8>> = (0..4).map(|k| bytes(&bodies(n, k as f32 * 0.4))).collect();
        let (mut builds, mut traces, mut seen) = ([Vec::new(), Vec::new()], [Vec::new(), Vec::new()], Vec::new());
        for i in 0..BUILDS {
            gpu.queue.write_buffer(&corners, 0, &poses[i % poses.len()]);
            for (at, bytes) in layout.frame(base, n) {
                gpu.queue.write_buffer(&corners, at, &bytes);
            }
            // Turn about, so neither always follows the upload.
            for arm in [i % 2, 1 - i % 2] {
                let (_, blas, tlas, group) = &arms[arm];
                let size = size(n);
                let entry = wgpu::BlasBuildEntry {
                    blas,
                    geometry: wgpu::BlasGeometries::TriangleGeometries(vec![wgpu::BlasTriangleGeometry { size: &size, vertex_buffer: &corners, first_vertex: 0, vertex_stride: 12, index_buffer: None, first_index: None, transform_buffer: None, transform_buffer_offset: None }]),
                };
                let ms = gpu.timed(|e| e.build_acceleration_structures([&entry], [tlas]))?;
                asked += arm as u64;
                // The first few: caches and clocks.
                if i >= 8 {
                    builds[arm].push(ms);
                }
                if i % 12 == 11 {
                    traces[arm].push(gpu.timed(|e| {
                        let mut pass = e.begin_compute_pass(&Default::default());
                        pass.set_pipeline(&pipeline);
                        pass.set_bind_group(0, group, &[]);
                        for _ in 0..TRACES {
                            pass.dispatch_workgroups(SIDE / 8, SIDE / 8, 1);
                        }
                    })?);
                }
                if i == BUILDS - 1 {
                    let t: Vec<f32> = gpu.read(&hits)?.as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)).collect();
                    seen.push((arm, t));
                }
            }
        }
        gpu.sound()?;
        seen.sort_by_key(|s| s.0);
        let met = seen[0].1.iter().filter(|t| **t >= 0.0).count();
        let differ = seen[0].1.iter().zip(&seen[1].1).filter(|(a, b)| (*a - *b).abs() > 0.05).count();
        let [ordinary, own] = builds.map(middle);
        let [a, b] = traces.map(|t| middle(t).0);
        println!("{n:>9} {:>8} | {:.3} ({:.3}), {:.3} ({:.3}) = {:.2}x | {a:.3}, {b:.3} | {differ} of {} ({met} meet something)", clusters_of(n), ordinary.0, ordinary.1, own.0, own.1, ordinary.0 / own.0, seen[0].1.len());
        // An edge met on one side in one and on the other in the other is no fault.
        if met < 1000 || differ > seen[0].1.len() / 1000 {
            wrong.push(format!("{n} triangles: {differ} rays differ, {met} meet something"));
        }
    }
    let (built, left) = counts();
    println!("built as clusters {built} of {asked}, left to the usual command {left}");
    if built != asked {
        wrong.push("not every build was one of clusters".into());
    }
    // SAFETY: a query of sizes; the entries name no buffer.
    unsafe {
        use wgpu::hal::{self, Device as _};
        let hal_device = device.as_hal::<Vulkan>().ok_or("not Vulkan")?;
        for (name, flags) in [("ordinary", wgpu::AccelerationStructureFlags::PREFER_FAST_BUILD), ("clusters", FLAGS)] {
            let entries = hal::AccelerationStructureEntries::Triangles(vec![hal::AccelerationStructureTriangles { vertex_buffer: None, vertex_format: wgpu::VertexFormat::Float32x3, first_vertex: 0, vertex_count: 3 * MOST, vertex_stride: 0, indices: None, transform: None, flags: wgpu::AccelerationStructureGeometryFlags::OPAQUE }]);
            let s = hal_device.get_acceleration_structure_build_sizes(&hal::GetAccelerationStructureBuildSizesDescriptor { entries: &entries, flags });
            println!("memory for {MOST} triangles, {name}: {:.1} MiB kept, {:.1} MiB of scratch", s.acceleration_structure_size as f64 / 1048576.0, s.build_scratch_size as f64 / 1048576.0);
        }
    }
    gpu.sound()?;
    if wrong.is_empty() {
        Ok(())
    } else {
        Err(wrong.join("; "))
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let name = args.iter().position(|a| a == "--adapter").and_then(|i| args.get(i + 1)).cloned().unwrap_or_default().to_lowercase();
    let mut desc = wgpu::InstanceDescriptor::new_without_display_handle();
    desc.backends = wgpu::Backends::VULKAN;
    desc.flags = if args.iter().any(|a| a == "--validation") { wgpu::InstanceFlags::DEBUG | wgpu::InstanceFlags::VALIDATION } else { wgpu::InstanceFlags::empty() };
    let instance = wgpu::Instance::new(desc);
    let mut able: Vec<wgpu::Adapter> = block_on(instance.enumerate_adapters(wgpu::Backends::VULKAN)).into_iter().filter(|a| a.get_info().name.to_lowercase().contains(&name)).collect();
    able.sort_by_key(|a| a.get_info().device_type != wgpu::DeviceType::DiscreteGpu);
    let Some(adapter) = able.first() else {
        eprintln!("no Vulkan adapter named {name:?}");
        std::process::exit(2);
    };
    if let Err(why) = run(adapter) {
        eprintln!("clusters-check: {why}");
        std::process::exit(1);
    }
    println!("clusters-check: done, both agree");
}
