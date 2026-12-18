//! 平台模块按基础能力与业务能力分组。公共设置、字典与翻译实现仍在 shared。
//!
//! 框架只内置 `base`（系统管理能力）。业务模块应放在 `modules/business/<domain>/`
//! 下，并在此登记为 `pub mod business;`。

pub mod base;