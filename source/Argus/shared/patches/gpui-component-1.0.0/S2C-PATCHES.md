# S2C patches

This is gpui-component 1.0.0 from crates.io (`gpui-component-1.0.0.crate`, SHA-256
`9f7120d6584a1008974c4cd47085dc7e3a418db22dc499fa2fac062961300339`, Apache-2.0) with one
change. Everything else is the published package, byte for byte.

Native menu icons without GDI+: `src/native_menu/windows.rs` draws PNG icons with
`tiny_skia` into a 32-bit DIB section, as it already did for SVG icons with `resvg`,
instead of starting GDI+ for them. The program then does not import `gdiplus.dll`, which
it would otherwise load at every start for the right-click menu of a text box, a menu
that has no icons. `Cargo.toml` drops the `Win32_Graphics_GdiPlus` feature, and the
comment in `src/native_menu/mod.rs` says which formats are drawn.

When gpui-component is updated, take the new package from crates.io and repeat the
change, or drop this copy if the new version no longer uses GDI+.
