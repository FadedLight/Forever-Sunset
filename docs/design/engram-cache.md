# Engram cache (Forever Sunset fork)

Plan and order: the fork's `notes/engram-cache-plan.md` (kept with the build tools, not shipped). In short: load identical assets once, keep a ready-to-upload copy on disk, drop leftover RAM copies, prove old and new loads decode to the same bytes; every part is a switch, off until proven.

Step 2, content sharing for textures (`nvf-assets` `TextureCache::set_content_sharing`): after a texture file's bytes are read, their BLAKE3 hash plus how the file is read (cube or not, usage, clamped edges, BC support) is the key. A second path with the same key gets the first path's image instead of a second decode. The cache holds only the image id, so the release sweep frees unused images as before. What differs between the two paths is the image's debug label and the per-path notes `authored` keeps. Off by default; `sharing_stats()` counts the hits and the bytes not decoded.
