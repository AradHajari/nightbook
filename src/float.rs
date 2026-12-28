//! The floating window: a small card above everything that shows what an agent just did with the memory. The page in it
//! (`web/src/float`) decides what is shown and for how long. This process gives it a window, and nothing else.

#[cfg(any(target_os = "macos", windows))]
mod place;
#[cfg(target_os = "macos")]
#[path = "float/mac.rs"]
mod system;
#[cfg(windows)]
#[path = "float/windows.rs"]
mod system;
#[cfg(any(target_os = "macos", windows))]
mod window;

mod keep;
pub use keep::keep;

/// Linux has no web view that is always there.
pub const EXISTS: bool = cfg!(any(target_os = "macos", windows));

#[cfg(any(target_os = "macos", windows))]
pub use window::run;

#[cfg(not(any(target_os = "macos", windows)))]
pub fn run(_: crate::home::Home) -> anyhow::Result<()> {
    anyhow::bail!("There is no floating window on this system")
}
