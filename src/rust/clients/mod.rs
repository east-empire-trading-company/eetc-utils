//! Clients for the EETC Data Hub, the EETC Notifications Manager and the
//! Claude API.
//!
//! Each client comes in two forms that are always compiled: an async one at the
//! module root and a blocking one under `blocking`. They share the request
//! building and response shaping, so the two cannot drift apart.

pub mod claude;
pub mod eetc_data;
pub mod eetc_notifications;
mod request;
