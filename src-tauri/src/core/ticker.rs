//! 고정 주기로 콜백을 호출하는 백그라운드 루프.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// 실행 중인 루프의 핸들. drop되면 루프를 멈춘다.
pub struct Ticker {
    running: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl Ticker {
    /// 루프를 멈추고 스레드 종료를 기다린다.
    pub fn stop(&mut self) {
        self.running.store(false, Ordering::Relaxed);
        if let Some(handle) = self.handle.take()
        {
            let _ = handle.join();
        }
    }
}

impl Drop for Ticker {
    fn drop(&mut self) {
        self.stop();
    }
}

/// interval 주기로 on_tick(dt)를 호출하는 스레드를 시작한다.
///
/// dt는 직전 호출 이후 경과한 초이며, 절전 복귀 등으로 크게 벌어진 경우 max_step으로 제한한다.
pub fn spawn<F>(name: &str, interval: Duration, max_step: Duration, mut on_tick: F) -> std::io::Result<Ticker>
where
    F: FnMut(f64) + Send + 'static,
{
    let running = Arc::new(AtomicBool::new(true));
    let flag = running.clone();
    let handle = std::thread::Builder::new().name(name.to_string()).spawn(move || {
        let mut last = Instant::now();
        while flag.load(Ordering::Relaxed)
        {
            let started = Instant::now();
            let step = started.duration_since(last).min(max_step);
            last = started;
            on_tick(step.as_secs_f64());

            let spent = started.elapsed();
            if spent < interval
            {
                std::thread::sleep(interval - spent);
            }
        }
    })?;
    Ok(Ticker { running, handle: Some(handle) })
}
