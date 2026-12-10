//! WebSocket messages, in each direction.

pub(crate) mod client;
pub(crate) mod server;

#[cfg(test)]
mod tests;

#[cfg(test)]
mod tests_v3;

#[cfg(test)]
mod tests_v4;

#[cfg(test)]
mod tests_v5;
