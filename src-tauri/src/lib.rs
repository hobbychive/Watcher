pub mod cli;
mod desktop;
mod detector;
mod engine;
pub mod i18n;
pub mod model;
mod store;
mod updates;
pub use desktop::run;
mod private_run;
#[cfg(test)]
mod tests;
