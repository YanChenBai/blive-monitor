//! 用固定的合成数据测量拼音搜索, 索引构建和日志输出不计入耗时

use std::hint::black_box;
use std::time::{Duration, Instant};

use blm_search::{Document, Index};

/// 参与搜索的条目数, 远多于实际会添加的直播间
const DOCUMENT_COUNT: usize = 2000;

/// 一次搜索允许的时间, 超过时以失败退出
const SEARCH_LIMIT: Duration = Duration::from_millis(5);

/// 两个词的查询, 同时用到文字和拼音
const QUERY: &str = "收录 mkrc";

fn main() -> std::process::ExitCode {
    tracing_subscriber::fmt().without_time().init();

    let mut index = Index::new();
    for number in 0..DOCUMENT_COUNT {
        let title = if number % 10 == 0 {
            "深夜猫咖日常"
        } else {
            "深夜音乐电台"
        };

        index.insert(
            number,
            Document {
                texts: vec![format!("主播 {number}"), title.into(), "收录".into()],
                identifiers: vec![number.to_string()],
                is_live: number % 3 == 0,
            },
        );
    }

    let start = Instant::now();
    let matches = black_box(index.search(black_box(QUERY)));
    let elapsed = start.elapsed();

    tracing::info!(
        documents = DOCUMENT_COUNT,
        matches = matches.len(),
        elapsed_ms = elapsed.as_secs_f64() * 1000.0,
        "搜索完成"
    );

    if elapsed > SEARCH_LIMIT {
        return std::process::ExitCode::FAILURE;
    }

    std::process::ExitCode::SUCCESS
}
