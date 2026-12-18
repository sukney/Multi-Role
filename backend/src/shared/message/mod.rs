//! 消息中心共享层：实体、DTO、模板渲染、渠道适配、投递 worker、实时通道与业务服务。
//!
//! 单 schema（`public`）平台端实现。

pub mod dto;
pub mod models;
pub mod provider;
pub mod realtime;
pub mod service;
pub mod template;
pub mod worker;
