//! 모니터 구성이 바뀌었을 때 옛 화면과 새 화면을 짝짓는다.

use crate::world::model::dto::MonitorArea;

/// 두 화면을 같은 화면으로 볼지 정하는 규칙.
type SameScreen = fn(&MonitorArea, &MonitorArea) -> bool;

/// 가까운 것부터 차례로 적용한다. OS가 화면의 영구 ID를 주지 않아 모양으로 짝짓는다.
const RULES: [SameScreen; 3] = [
    // 그대로 있는 화면: 자리, 크기, 배율이 모두 같다.
    |old, new| old.bounds == new.bounds && old.scale == new.scale,
    // 자리만 옮겨진 화면: 크기와 배율이 같다. 주 모니터가 바뀌면 좌표 원점이 달라져 모든 화면의 자리가 바뀐다.
    |old, new| old.bounds.width == new.bounds.width && old.bounds.height == new.bounds.height && old.scale == new.scale,
    // 해상도나 배율만 바뀐 화면: 왼쪽 위 자리가 같다.
    |old, new| old.bounds.x == new.bounds.x && old.bounds.y == new.bounds.y,
];

/// 옛 구성의 화면마다 새 구성에서 같은 화면으로 볼 것의 자리(new 안의 순서)를 돌려준다. 짝이 없으면(사라진 화면) None이다.
/// 새 화면 하나는 옛 화면 하나하고만 짝이 된다. 크기가 같은 화면이 여럿이면 목록 순서대로 짝짓는다.
pub fn match_monitors(old: &[MonitorArea], new: &[MonitorArea]) -> Vec<Option<usize>> {
    let mut matches = vec![None; old.len()];
    let mut taken = vec![false; new.len()];
    for same in RULES
    {
        for (from, before) in old.iter().enumerate()
        {
            if matches[from].is_some()
            {
                continue;
            }
            if let Some(to) = (0..new.len()).find(|&to| !taken[to] && same(before, &new[to]))
            {
                matches[from] = Some(to);
                taken[to] = true;
            }
        }
    }
    matches
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::utils::geometry::Rect;

    fn monitor(index: usize, x: f64, y: f64, width: f64, height: f64, scale: f64) -> MonitorArea {
        MonitorArea { index, bounds: Rect::new(x, y, width, height), work: Rect::new(x, y, width, height - 40.0), scale }
    }

    #[test]
    fn screens_that_stay_put_keep_their_match_when_another_is_added_or_removed() {
        let laptop = monitor(0, 0.0, 0.0, 1512.0, 982.0, 2.0);
        let external = monitor(1, 1512.0, -458.0, 2560.0, 1440.0, 1.0);
        assert_eq!(match_monitors(&[laptop.clone()], &[laptop.clone(), external.clone()]), vec![Some(0)]);
        assert_eq!(match_monitors(&[laptop.clone(), external], &[laptop]), vec![Some(0), None]);
    }

    /// 노트북 덮개를 닫으면 외부 모니터가 주 모니터가 되어 (0, 0)으로 온다.
    #[test]
    fn a_screen_that_only_moved_is_found_by_its_size() {
        let old = [monitor(0, 0.0, 0.0, 1512.0, 982.0, 2.0), monitor(1, 1512.0, -458.0, 2560.0, 1440.0, 1.0)];
        let new = [monitor(0, 0.0, 0.0, 2560.0, 1440.0, 1.0)];
        assert_eq!(match_monitors(&old, &new), vec![None, Some(0)]);
    }

    #[test]
    fn a_screen_whose_resolution_changed_is_found_by_its_corner() {
        let old = [monitor(0, 0.0, 0.0, 1512.0, 982.0, 2.0), monitor(1, 1512.0, 0.0, 1920.0, 1080.0, 1.0)];
        let new = [monitor(0, 0.0, 0.0, 1800.0, 1169.0, 2.0), monitor(1, 1800.0, 0.0, 1920.0, 1080.0, 1.0)];
        assert_eq!(match_monitors(&old, &new), vec![Some(0), Some(1)]);
    }

    #[test]
    fn a_new_screen_is_matched_only_once() {
        let old = [monitor(0, 0.0, 0.0, 1920.0, 1080.0, 1.0), monitor(1, 1920.0, 0.0, 1920.0, 1080.0, 1.0)];
        let new = [monitor(0, 0.0, 0.0, 1920.0, 1080.0, 1.0)];
        assert_eq!(match_monitors(&old, &new), vec![Some(0), None]);
        assert_eq!(match_monitors(&new, &old), vec![Some(0)]);
    }

    #[test]
    fn unrelated_screens_and_empty_lists_have_no_match() {
        let old = [monitor(0, 0.0, 0.0, 1920.0, 1080.0, 1.0)];
        let new = [monitor(0, 100.0, 50.0, 1280.0, 720.0, 1.0)];
        assert_eq!(match_monitors(&old, &new), vec![None]);
        assert_eq!(match_monitors(&old, &[]), vec![None]);
        assert!(match_monitors(&[], &new).is_empty());
    }
}
