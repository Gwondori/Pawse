//! 모니터 구성이 바뀌었는지 지켜본다.

use crate::world::model::dto::MonitorArea;

/// 읽은 모니터 구성을 지금 쓰는 구성과 견준다. 다른 구성이 settle_reads번 이어서 똑같이 읽혀야 바뀐 것으로 본다.
/// 모니터를 꽂거나 뽑을 때, 절전에서 돌아올 때 OS가 잠깐 거쳐 가는 구성을 오버레이와 펫이 따라다니지 않게 한다.
pub struct LayoutWatcher {
    current: Vec<MonitorArea>,
    /// 지금 구성과 다르게 읽힌 구성과, 그 구성이 이어서 읽힌 횟수.
    candidate: Vec<MonitorArea>,
    seen: u32,
    settle_reads: u32,
}

impl LayoutWatcher {
    pub fn new(current: Vec<MonitorArea>, settle_reads: u32) -> Self {
        Self { current, candidate: Vec::new(), seen: 0, settle_reads }
    }

    /// 방금 읽은 구성을 알린다. 바뀐 구성으로 받아들이면 그 구성을 돌려준다.
    /// 모니터가 하나도 없다고 읽히면(절전, 화면 꺼짐) 지금 구성을 그대로 둔다. 펫을 옮길 화면도, 오버레이를 둘 화면도 없다.
    pub fn observe(&mut self, monitors: Vec<MonitorArea>) -> Option<Vec<MonitorArea>> {
        if monitors.is_empty() || monitors == self.current
        {
            self.candidate.clear();
            self.seen = 0;
            return None;
        }
        if monitors == self.candidate
        {
            self.seen += 1;
        }
        else
        {
            self.candidate = monitors;
            self.seen = 1;
        }
        if self.seen < self.settle_reads
        {
            return None;
        }
        self.current = std::mem::take(&mut self.candidate);
        self.seen = 0;
        Some(self.current.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::utils::geometry::Rect;

    fn monitor(index: usize, x: f64) -> MonitorArea {
        MonitorArea { index, bounds: Rect::new(x, 0.0, 1000.0, 800.0), work: Rect::new(x, 25.0, 1000.0, 700.0), scale: 1.0 }
    }

    #[test]
    fn a_new_layout_is_accepted_only_after_it_is_read_the_same_several_times() {
        let one = vec![monitor(0, 0.0)];
        let two = vec![monitor(0, 0.0), monitor(1, 1000.0)];
        let mut watcher = LayoutWatcher::new(one.clone(), 2);
        assert_eq!(watcher.observe(one.clone()), None);
        assert_eq!(watcher.observe(two.clone()), None);
        assert_eq!(watcher.observe(two.clone()), Some(two.clone()));
        // 받아들인 구성은 다시 알리지 않는다.
        assert_eq!(watcher.observe(two.clone()), None);
        assert_eq!(watcher.observe(one.clone()), None);
        assert_eq!(watcher.observe(one.clone()), Some(one));
    }

    #[test]
    fn layouts_that_come_and_go_are_ignored() {
        let one = vec![monitor(0, 0.0)];
        let two = vec![monitor(0, 0.0), monitor(1, 1000.0)];
        let moved = vec![monitor(0, 0.0), monitor(1, -1000.0)];
        let mut watcher = LayoutWatcher::new(one.clone(), 2);
        // 잠깐 다르게 읽혔다가 원래대로 돌아오면 처음부터 다시 센다.
        assert_eq!(watcher.observe(two.clone()), None);
        assert_eq!(watcher.observe(one), None);
        assert_eq!(watcher.observe(two.clone()), None);
        // 읽을 때마다 다른 구성이면 마지막 구성이 이어질 때까지 기다린다.
        assert_eq!(watcher.observe(moved.clone()), None);
        assert_eq!(watcher.observe(moved.clone()), Some(moved));
    }

    #[test]
    fn a_layout_without_monitors_is_never_accepted() {
        let one = vec![monitor(0, 0.0)];
        let mut watcher = LayoutWatcher::new(one.clone(), 1);
        assert_eq!(watcher.observe(Vec::new()), None);
        assert_eq!(watcher.observe(Vec::new()), None);
        assert_eq!(watcher.observe(one), None);
    }

    #[test]
    fn a_change_of_the_work_area_alone_counts_as_a_new_layout() {
        let one = vec![monitor(0, 0.0)];
        let mut taller = one.clone();
        taller[0].work = Rect::new(0.0, 25.0, 1000.0, 775.0);
        let mut watcher = LayoutWatcher::new(one, 1);
        assert_eq!(watcher.observe(taller.clone()), Some(taller));
    }
}
