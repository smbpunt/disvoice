//! WebSocket messages, in each direction.

pub(crate) mod client;
pub(crate) mod file_requests;
pub(crate) mod frame;
pub(crate) mod gifs;
pub(crate) mod server;
pub(crate) mod storage;

#[cfg(test)]
mod tests;

#[cfg(test)]
mod tests_v3;

#[cfg(test)]
mod tests_v4;

#[cfg(test)]
mod tests_v5;

#[cfg(test)]
mod tests_v6;
