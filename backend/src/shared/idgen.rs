//! 雪花 ID 生成器
//!
//! 基于 yitter IdGenerator 的 Rust 版本（crate: yit_id_generator）。
//! 默认 WorkerIdBitLength=6 + SeqBitLength=6，生成的 ID 远小于 2^53，
//! 前端 JavaScript 用 number 承载不会丢精度。
//!
//! 所有参数通过 `IdGeneratorConfig` 配置（来自环境变量）。

use crate::shared::config::IdGeneratorConfig;
use yit_id_generator::{IdGeneratorOptions, YitIdHelper};

/// 初始化雪花 ID 生成器（进程启动时调用一次，必须在首次 `next_id()` 之前）
pub fn init(cfg: &IdGeneratorConfig) {
    let mut options = IdGeneratorOptions::New(cfg.worker_id);
    options.Method = cfg.method;
    options.BaseTime = cfg.base_time;
    options.WorkerId = cfg.worker_id;
    options.WorkerIdBitLength = cfg.worker_id_bit_length;
    options.SeqBitLength = cfg.seq_bit_length;
    options.MaxSeqNumber = cfg.max_seq_number;
    options.MinSeqNumber = cfg.min_seq_number;
    options.TopOverCostCount = cfg.top_over_cost_count;

    YitIdHelper::SetIdGenerator(options);
    tracing::info!(
        "snowflake id generator initialized (worker_id={}, worker_id_bit_length={}, seq_bit_length={}, method={})",
        cfg.worker_id,
        cfg.worker_id_bit_length,
        cfg.seq_bit_length,
        cfg.method
    );
}

/// 生成一个新的雪花 ID（趋势递增，全局唯一）
pub fn next_id() -> i64 {
    YitIdHelper::NextId()
}
