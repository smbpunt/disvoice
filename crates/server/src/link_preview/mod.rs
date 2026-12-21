//! Link previews (F381 to F428). Protocol 10 is spoken, but no preview is
//! loaded yet: the requests are refused and nothing is sent.

mod requests;

pub(crate) use requests::handle;
