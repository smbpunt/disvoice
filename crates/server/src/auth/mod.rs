//! Authentication: challenge signature, server password, identity and
//! nickname, admin token, per-IP attempt limit.

pub(crate) mod admin_token;
pub(crate) mod limiter;
pub(crate) mod login;
pub(crate) mod password;
pub(crate) mod password_work;
pub(crate) mod signature;
