//! The screen goes from the launcher to the game and back (Windows; Light, 2026-12-26: "when you
//! launch the game. The menu fails to swap to game", with the launcher over the whole screen).
//!
//! Windows lets a program take the foreground only under conditions: it is the foreground
//! program, was started by it, or was allowed by it, and the allowance is lost at the player's
//! next input elsewhere [documented: Microsoft Learn, "SetForegroundWindow function" and
//! "AllowSetForegroundWindow function", Remarks]. The game's window opens long after Play was
//! pressed, so the launcher, still in front then, gives the foreground away itself:
//!
//! 1. A thread waits for the game's window. While one of the launcher's windows is in front, the
//!    game's is put in front instead. With another program in front nothing takes the focus: the
//!    player went there.
//! 2. A launcher that fills its monitor, or that could not hand over, is minimized. One in an
//!    ordinary window stays where it was, behind the game.
//! 3. Loading a save starts the game again as a new process, the old one's child
//!    (engine/nvforever/src/handoff.rs), so the thread follows the children of the same program.
//!    Every run has another one, its exit helper (`--watch-exit`, exit_watch.rs), which ends just
//!    after it: only a child that goes on running is the next run.
//! 4. When the last one has ended (closed, crashed, or never opened a window), a launcher
//!    minimized here comes back, with the focus if the game had it. Otherwise only its taskbar
//!    button flashes.
//!
//! A message box of the game (it cannot start) gets the focus too, and the launcher stays.

/// The fewest pixels a side of a window worth handing the screen to: winit's own hidden helper
/// window has none [our choice].
#[cfg(any(windows, test))]
const SMALLEST: i32 = 64;

/// Left, top, right, bottom, in physical pixels.
#[cfg(any(windows, test))]
type Area = [i32; 4];

/// Whether a window over `window` hides the whole of `monitor`: full screen, or maximized over
/// the work area (`work`, the monitor without the taskbar).
#[cfg(any(windows, test))]
fn fills(window: Area, work: Area) -> bool {
    window[0] <= work[0] && window[1] <= work[1] && window[2] >= work[2] && window[3] >= work[3]
}

/// Whether the game was in front when it was last seen. A new run (a save loaded) opens its
/// window seconds after it starts: until it has been in front itself, the run before it counts.
#[cfg(any(windows, test))]
#[derive(Default)]
struct InFront {
    now: bool,
    this_run: bool,
}

#[cfg(any(windows, test))]
impl InFront {
    fn see(&mut self, front: bool) {
        if front {
            *self = InFront { now: true, this_run: true };
        } else if self.this_run {
            self.now = false;
        }
    }

    fn next_run(&mut self) {
        self.this_run = false;
    }
}

/// A process: its id, its parent's, its program's file name.
#[cfg(any(windows, test))]
struct Process {
    id: u32,
    parent: u32,
    program: String,
}

/// The children of `old` of the same program: its exit helper, and the run that goes on for it.
#[cfg(any(windows, test))]
fn same_program(old: u32, program: &str, processes: &[Process]) -> Vec<u32> {
    if program.is_empty() {
        return Vec::new();
    }
    processes.iter().filter(|p| p.parent == old && p.id != old && p.program.eq_ignore_ascii_case(program)).map(|p| p.id).collect()
}

/// The one of `children` that goes on: those `running` says have ended are dropped until `over`
/// says the wait is over. Of several left the last, which Windows started last [observed: the
/// list of processes is in the order of their start].
#[cfg(any(windows, test))]
fn goes_on<T>(mut children: Vec<T>, running: impl Fn(&T) -> bool, mut over: impl FnMut() -> bool) -> Option<T> {
    loop {
        children.retain(&running);
        if children.is_empty() || over() {
            return children.pop();
        }
    }
}

#[cfg(windows)]
pub use imp::{hand_over, program_of, Running};

/// Elsewhere the desktop places a new window itself.
#[cfg(not(windows))]
pub fn hand_over(_game: u32, _exe: &std::path::Path) {}

#[cfg(windows)]
#[allow(unsafe_code)] // Win32 calls; the lint denies it elsewhere (Cargo.toml).
mod imp {
    use super::{fills, goes_on, same_program, Area, InFront, Process, SMALLEST};
    use std::os::windows::process::ExitStatusExt;
    use std::path::Path;
    use std::process::ExitStatus;
    use std::time::{Duration, Instant};
    use windows_sys::core::BOOL;
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, HWND, INVALID_HANDLE_VALUE, LPARAM, RECT, WAIT_OBJECT_0, WAIT_TIMEOUT};
    use windows_sys::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS};
    use windows_sys::Win32::System::Threading::{GetExitCodeProcess, OpenProcess, WaitForSingleObject, INFINITE, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        AllowSetForegroundWindow, EnumWindows, FlashWindow, GetClassNameW, GetForegroundWindow, GetWindow, GetWindowLongPtrW, GetWindowRect, GetWindowThreadProcessId, IsIconic, IsWindowVisible,
        SetForegroundWindow, ShowWindowAsync, GWL_EXSTYLE, GW_OWNER, SW_RESTORE, SW_SHOWMINNOACTIVE, WS_EX_TOOLWINDOW,
    };

    /// Between two looks for the game's window [our choice].
    const LOOK: Duration = Duration::from_millis(100);
    /// Between two looks at who is in front while the game is played [our choice].
    const WATCH: Duration = Duration::from_millis(500);
    /// How long a run's exit helper may outlive it: it writes at most two lines [our choice].
    const HELPER: Duration = Duration::from_secs(2);
    /// Between two looks at whether it has ended [our choice].
    const HELPER_LOOK: Duration = Duration::from_millis(20);
    /// Looks the game's window gets to come to the front before the launcher steps aside anyway.
    const TRIES: u32 = 10;

    /// Hands the screen to the game with process id `game`, started from `exe`, and takes it
    /// back when it ends (module notes). Called right after the start, on the window's thread;
    /// returns at once.
    pub fn hand_over(game: u32, exe: &Path) {
        // SAFETY: names a process only; refused when this program is not in front.
        unsafe { AllowSetForegroundWindow(game) };
        let Some(process) = Running::open(game) else { return };
        let program = exe.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        // Without the thread the game plays as before, only not brought to the front.
        let _ = std::thread::Builder::new().name("nvf-launcher-front".into()).spawn(move || follow(process, &program));
    }

    /// The file name of process `id`'s program; empty when there is no such process.
    pub fn program_of(id: u32) -> String {
        processes().into_iter().find(|p| p.id == id).map(|p| p.program).unwrap_or_default()
    }

    /// A process that can be waited for.
    pub struct Running {
        id: u32,
        handle: HANDLE,
    }

    // SAFETY: a process handle belongs to the process, not to the thread that opened it.
    unsafe impl Send for Running {}

    impl Running {
        fn open(id: u32) -> Option<Self> {
            // SAFETY: no pointers; a null handle is checked.
            let handle = unsafe { OpenProcess(PROCESS_SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION, 0, id) };
            (!handle.is_null()).then_some(Running { id, handle })
        }

        /// The run of `program` that goes on for process `old`, which has ended (module notes, 3);
        /// `None` once every child of it has ended too. Takes up to [`HELPER`].
        pub fn after(old: u32, program: &str) -> Option<Self> {
            let children: Vec<Self> = same_program(old, program, &processes()).into_iter().filter_map(Self::open).collect();
            let end = Instant::now() + HELPER;
            goes_on(children, |c| c.runs_after(Duration::ZERO), || {
                std::thread::sleep(HELPER_LOOK);
                Instant::now() >= end
            })
        }

        pub fn id(&self) -> u32 {
            self.id
        }

        /// Waits for the process to end: how it did.
        pub fn wait(&self) -> std::io::Result<ExitStatus> {
            let mut code = 0;
            // SAFETY: the handle is this value's own, open until it is dropped; `code` outlives
            // the call.
            let known = unsafe { WaitForSingleObject(self.handle, INFINITE) == WAIT_OBJECT_0 && GetExitCodeProcess(self.handle, &mut code) != 0 };
            if known { Ok(ExitStatus::from_raw(code)) } else { Err(std::io::Error::last_os_error()) }
        }

        /// Waits at most `time`; whether the process still runs.
        fn runs_after(&self, time: Duration) -> bool {
            // SAFETY: the handle is this value's own, open until it is dropped.
            unsafe { WaitForSingleObject(self.handle, time.as_millis() as u32) == WAIT_TIMEOUT }
        }
    }

    impl Drop for Running {
        fn drop(&mut self) {
            // SAFETY: opened by `open`, closed once.
            unsafe { CloseHandle(self.handle) };
        }
    }

    fn follow(mut game: Running, program: &str) {
        let mut front = InFront::default();
        let mut aside = None;
        if let Some(window) = wait_for_window(&game) {
            aside = step_aside(&game, window);
        }
        // A new run is owed the front the run before it had, until it has been there itself.
        let mut owed = false;
        loop {
            while game.runs_after(WATCH) {
                let now = in_front();
                front.see(now == game.id);
                owed &= now != game.id;
                if owed {
                    if let Some(w) = windows_of(game.id).first() {
                        give(w.handle);
                    }
                }
            }
            // Held until the next one is found, so its id is not given to another process.
            let Some(next) = Running::after(game.id, program) else { break };
            game = next;
            front.next_run();
            owed = front.now;
        }
        if let Some(launcher) = aside {
            come_back(launcher, front.now);
        }
    }

    /// The game's window once it is up; `None` when the game ended without one. A message box
    /// of the game's meanwhile gets the focus, once.
    fn wait_for_window(game: &Running) -> Option<HWND> {
        let mut asked = None;
        while game.runs_after(LOOK) {
            let windows = windows_of(game.id);
            if let Some(w) = windows.iter().find(|w| !w.dialog) {
                return Some(w.handle);
            }
            if let Some(w) = windows.first().filter(|w| asked != Some(w.handle)) {
                asked = Some(w.handle);
                give(w.handle);
            }
        }
        None
    }

    /// Puts the game in front and the launcher out of its way; the launcher's window when it
    /// was minimized for it.
    fn step_aside(game: &Running, window: HWND) -> Option<HWND> {
        let mine = std::process::id();
        let had_it = in_front() == mine;
        let mut tries = 0;
        while in_front() == mine && tries < TRIES {
            give(window);
            tries += 1;
            if !game.runs_after(LOOK) {
                return None;
            }
        }
        let launcher = windows_of(mine).into_iter().find(|w| !w.dialog)?;
        let stuck = had_it && in_front() == mine;
        if !stuck && !work_area(launcher.handle).is_some_and(|work| fills(launcher.area, work)) {
            return None;
        }
        // SAFETY: this program's own window; the call posts to its thread and does not wait.
        unsafe { ShowWindowAsync(launcher.handle, SW_SHOWMINNOACTIVE) };
        Some(launcher.handle)
    }

    /// The launcher's window back, unless the player opened it meanwhile.
    fn come_back(launcher: HWND, focus: bool) {
        // SAFETY: this program's own window; the calls fail harmlessly if it has gone.
        unsafe {
            if IsIconic(launcher) == 0 {
                return;
            }
            if focus {
                ShowWindowAsync(launcher, SW_RESTORE);
                SetForegroundWindow(launcher);
            } else {
                FlashWindow(launcher, 1);
            }
        }
    }

    /// Gives the foreground to `window` if one of the launcher's windows has it, or none does.
    fn give(window: HWND) {
        let front = in_front();
        if front == std::process::id() || front == 0 {
            // SAFETY: names a window only; the call fails harmlessly if it has gone.
            unsafe { SetForegroundWindow(window) };
        }
    }

    /// The process whose window has the focus; 0 for none.
    fn in_front() -> u32 {
        // SAFETY: reads only; a null window gives no process.
        unsafe { process_of(GetForegroundWindow()) }
    }

    fn process_of(window: HWND) -> u32 {
        let mut id = 0;
        if !window.is_null() {
            // SAFETY: `id` outlives the call.
            unsafe { GetWindowThreadProcessId(window, &mut id) };
        }
        id
    }

    struct Shown {
        handle: HWND,
        area: Area,
        dialog: bool,
    }

    /// The windows of process `id` a player sees: visible, of some size, no tool window and
    /// none that belongs to another one. Topmost first, as Windows lists them.
    fn windows_of(id: u32) -> Vec<Shown> {
        struct Search {
            id: u32,
            found: Vec<Shown>,
        }
        unsafe extern "system" fn each(window: HWND, search: LPARAM) -> BOOL {
            // SAFETY: `search` is the `Search` below, alive for the whole of `EnumWindows`,
            // which calls this on the same thread.
            let search = unsafe { &mut *(search as *mut Search) };
            if process_of(window) != search.id {
                return 1;
            }
            let mut r = RECT::default();
            let mut class = [0u16; 16];
            // SAFETY: only asks about `window`; the buffers outlive the calls and their real
            // sizes are given.
            let (seen, n) = unsafe {
                let seen = IsWindowVisible(window) != 0
                    && GetWindow(window, GW_OWNER).is_null()
                    && GetWindowLongPtrW(window, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW == 0
                    && GetWindowRect(window, &mut r) != 0;
                (seen, GetClassNameW(window, class.as_mut_ptr(), class.len() as i32))
            };
            // A minimized window is an icon's size away from the screen, and is not one to hand
            // the screen to.
            if seen && r.right - r.left >= SMALLEST && r.bottom - r.top >= SMALLEST {
                // "#32770" is a dialog box's class [documented: Microsoft Learn, "About Window
                // Classes", System Classes]; a message box is one.
                let dialog = String::from_utf16_lossy(&class[..n.max(0) as usize]) == "#32770";
                search.found.push(Shown { handle: window, area: [r.left, r.top, r.right, r.bottom], dialog });
            }
            1
        }
        let mut search = Search { id, found: Vec::new() };
        // SAFETY: `each` matches the callback's type and `search` outlives the call.
        unsafe { EnumWindows(Some(each), &mut search as *mut Search as LPARAM) };
        search.found
    }

    /// The part of the window's monitor the taskbar leaves free.
    fn work_area(window: HWND) -> Option<Area> {
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        // SAFETY: `info` says its own size and outlives the call.
        let ok = unsafe { GetMonitorInfoW(MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST), &mut info) };
        let r = info.rcWork;
        (ok != 0).then_some([r.left, r.top, r.right, r.bottom])
    }

    fn processes() -> Vec<Process> {
        let mut all = Vec::new();
        let mut e = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        // SAFETY: `e` says its own size; the snapshot is checked and closed once.
        unsafe {
            let list = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            if list == INVALID_HANDLE_VALUE {
                return all;
            }
            let mut more = Process32FirstW(list, &mut e);
            while more != 0 {
                let end = e.szExeFile.iter().position(|c| *c == 0).unwrap_or(e.szExeFile.len());
                all.push(Process { id: e.th32ProcessID, parent: e.th32ParentProcessID, program: String::from_utf16_lossy(&e.szExeFile[..end]) });
                more = Process32NextW(list, &mut e);
            }
            CloseHandle(list);
        }
        all
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_launcher_over_the_whole_monitor_fills_it() {
        let work = [0, 0, 2560, 1392];
        assert!(fills([0, 0, 2560, 1440], work), "full screen");
        assert!(fills([-8, -8, 2568, 1400], work), "maximized");
        assert!(!fills([200, 100, 1480, 860], work), "an ordinary window");
        assert!(!fills([0, 0, 1280, 1392], work), "half the screen");
        assert!(fills([-1920, 0, 0, 1080], [-1920, 0, 0, 1040]), "the monitor on the left");
        const { assert!(SMALLEST > 0) };
    }

    #[test]
    fn a_loaded_save_goes_on_in_the_child_of_the_same_program() {
        let p = |id, parent, program: &str| Process { id, parent, program: program.into() };
        let all = [p(4, 0, "System"), p(10, 4, "nvforever-launcher.exe"), p(20, 10, "nvforever.exe"), p(21, 20, "conhost.exe"), p(25, 20, "nvforever.exe"), p(30, 20, "NVForever.exe"), p(40, 99, "nvforever.exe")];
        assert_eq!(same_program(20, "nvforever.exe", &all), [25, 30], "the helper stands before the next run");
        assert!(same_program(30, "nvforever.exe", &all).is_empty(), "the last run");
        assert!(same_program(20, "", &all).is_empty(), "a program not known is not followed");
        assert!(same_program(10, "forever-sunset-helper.exe", &all).is_empty());
    }

    #[test]
    fn the_exit_helper_is_not_the_next_run() {
        // Looks go by; each child runs until the look given for it.
        let after = |children: &[(u32, u32)]| {
            let look = std::cell::Cell::new(0);
            goes_on(children.to_vec(), |c| c.1 > look.get(), || {
                look.set(look.get() + 1);
                look.get() >= 10
            })
            .map(|c| c.0)
        };
        assert_eq!(after(&[(25, 3), (30, 99)]), Some(30), "a loaded save, the helper listed first");
        assert_eq!(after(&[(30, 99), (25, 3)]), Some(30), "and listed last");
        assert_eq!(after(&[(25, 3)]), None, "the game closed or crashed: only its helper was left");
        assert_eq!(after(&[]), None);
        assert_eq!(after(&[(25, 99), (30, 99)]), Some(30), "a helper that hangs: the newest");
    }

    #[test]
    fn the_focus_comes_back_only_from_the_game() {
        let mut f = InFront::default();
        f.see(false);
        assert!(!f.now, "never in front");
        f.see(true);
        assert!(f.now);
        // A save loaded: the new run's window is not up yet.
        f.next_run();
        f.see(false);
        assert!(f.now, "the run before it was in front");
        f.see(true);
        f.see(false);
        assert!(!f.now, "the player went to another program");
    }
}

/// The whole hand-over with real windows: this test program is the launcher, full screen, and
/// copies of it are the game and the run a loaded save goes on in. It takes the screen for some
/// seconds, so it runs only by hand:
/// `cargo test --release --locked -p nvf-launcher --lib front::windows_tests -- --ignored --nocapture`.
#[cfg(all(test, windows))]
#[allow(unsafe_code)] // Win32 calls; the lint denies it elsewhere (Cargo.toml).
mod windows_tests {
    use crate::watch::{Poll, Watch};
    use std::process::Command;
    use std::time::{Duration, Instant};
    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DispatchMessageW, GetForegroundWindow, GetSystemMetrics, GetWindowThreadProcessId, IsIconic, PeekMessageW, RegisterClassW, SetForegroundWindow, TranslateMessage, MSG,
        PM_REMOVE, SM_CXSCREEN, SM_CYSCREEN, WNDCLASSW, WS_POPUP, WS_VISIBLE,
    };

    const ROLE: &str = "NVF_FRONT_TEST_GAME";
    /// The run a helper waits for.
    const RUN: &str = "NVF_FRONT_TEST_RUN";
    const CODE: i32 = 77;
    const TEST: &str = "front::windows_tests::the_screen_goes_to_the_game_and_back";

    fn window(size: Option<(i32, i32)>) -> HWND {
        let wide = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
        let (class, title) = (wide("nvf-front-test"), wide("Forever Sunset test window"));
        // SAFETY: the strings outlive the calls; the window belongs to this thread, which
        // answers its messages in `answer`.
        unsafe {
            let instance = GetModuleHandleW(std::ptr::null());
            let c = WNDCLASSW { lpfnWndProc: Some(DefWindowProcW), hInstance: instance, lpszClassName: class.as_ptr(), ..Default::default() };
            RegisterClassW(&c);
            let (w, h) = size.unwrap_or((GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)));
            CreateWindowExW(0, class.as_ptr(), title.as_ptr(), WS_POPUP | WS_VISIBLE, 0, 0, w, h, std::ptr::null_mut(), std::ptr::null_mut(), instance, std::ptr::null())
        }
    }

    /// Answers this thread's window messages for `time`, or until `done`.
    fn answer(time: Duration, mut done: impl FnMut() -> bool) -> bool {
        let end = Instant::now() + time;
        while Instant::now() < end {
            let mut m = MSG::default();
            // SAFETY: `m` outlives the calls.
            unsafe {
                while PeekMessageW(&mut m, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                    TranslateMessage(&m);
                    DispatchMessageW(&m);
                }
            }
            if done() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        false
    }

    fn front() -> u32 {
        let mut id = 0;
        // SAFETY: `id` outlives the call; a null window leaves it 0.
        unsafe { GetWindowThreadProcessId(GetForegroundWindow(), &mut id) };
        id
    }

    fn game(role: &str) -> Command {
        let mut c = Command::new(std::env::current_exe().unwrap());
        c.args([TEST, "--exact", "--ignored"]).env(ROLE, role);
        c
    }

    #[test]
    #[allow(clippy::zombie_processes)] // The second game outlives the first on purpose; Windows has no zombies.
    #[ignore = "takes the screen for some seconds"]
    fn the_screen_goes_to_the_game_and_back() {
        match std::env::var(ROLE).as_deref() {
            Ok("helper") => {
                // The exit helper: ends a moment after the run that started it.
                let run = std::env::var(RUN).unwrap().parse().unwrap();
                while !super::program_of(run).is_empty() {
                    std::thread::sleep(Duration::from_millis(5));
                }
                std::thread::sleep(Duration::from_millis(200));
                return;
            }
            Ok(role) => {
                drop(game("helper").env(RUN, std::process::id().to_string()).spawn().unwrap());
                // The game: its window comes long after the start. The first run ends as a
                // loaded save goes on in the second.
                std::thread::sleep(Duration::from_secs(2));
                window(Some((900, 600)));
                answer(Duration::from_secs(3), || false);
                if role == "first" {
                    drop(game("second").spawn().unwrap());
                    return;
                }
                // The end of the last run is what the launcher must tell.
                std::process::exit(CODE);
            }
            Err(_) => println!("this program is the launcher"),
        }
        let me = std::process::id();
        let launcher = window(None);
        // SAFETY: this thread's own window.
        unsafe { SetForegroundWindow(launcher) };
        answer(Duration::from_millis(500), || false);
        assert_eq!(front(), me, "the test's window must be in front to begin with: run it from a terminal in front");
        // SAFETY: only asks about this thread's own window.
        let aside = || unsafe { IsIconic(launcher) != 0 };
        let first = game("first").spawn().unwrap();
        let id = first.id();
        super::hand_over(id, &std::env::current_exe().unwrap());
        let watch = Watch::start(first, None, Duration::ZERO, || ()).unwrap();
        let ended = std::cell::RefCell::new(None);
        let running = || {
            if ended.borrow().is_none() {
                match watch.poll() {
                    Poll::Ended(e) => *ended.borrow_mut() = Some(e),
                    Poll::Running => return true,
                }
            }
            false
        };
        answer(Duration::from_millis(1500), || false);
        assert!(!aside() && front() == me, "the launcher stays until the game's window is there");
        assert!(answer(Duration::from_secs(4), || front() == id), "the game comes to the front");
        assert!(answer(Duration::from_secs(2), aside), "the launcher is out of the way");
        // The first run ends about 5 s after its start, the second about 5 s later.
        assert!(!answer(Duration::from_secs(5), || !aside()), "it stays away while the loaded save goes on");
        assert!(running(), "the loaded save is the game still running");
        assert!(answer(Duration::from_secs(12), || !aside()), "it comes back when the game has closed");
        assert!(answer(Duration::from_secs(2), || !running()), "and its end is the game's");
        assert_eq!(ended.take().unwrap().status.unwrap().code(), Some(CODE), "the last run's own exit code, not its helper's");
        println!("in front at the end: {}", if front() == me { "the launcher" } else { "another program" });
    }
}
