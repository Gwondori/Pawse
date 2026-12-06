//! 모니터 하나에 해당하는 스냅샷을 만든다.

use crate::habitat::model::dto::{OverlaySnapshot, PatternView, Pose, PetView, SpeciesView, SurfaceKind, SurfaceView};
use crate::pet::model::coat::CoatPattern;
use crate::pet::model::config::SimConfig;
use crate::pet::model::pet::{Behavior, Fidget, Footing, Lounge, Outro, Pet};
use crate::pet::model::species::Species;
use crate::pet::service::lifecycle_service;
use crate::utils::geometry::{Rect, Span};
use crate::world::model::dto::{MonitorArea, Surface, SurfaceKey};

/// monitor 영역에 보이는 펫(과 선택적으로 발판)을 모니터 기준 좌표로 변환한다.
pub fn build(pets: &[Pet], surfaces: &[Surface], monitor: &MonitorArea, config: &SimConfig, show_surfaces: bool) -> OverlaySnapshot {
    let origin = &monitor.bounds;
    let views = pets.iter().filter_map(|pet| pet_view(pet, origin, config)).collect();
    let lines = if show_surfaces
    {
        surfaces.iter().flat_map(|surface| surface_views(surface, origin)).collect()
    }
    else
    {
        Vec::new()
    };
    OverlaySnapshot { pets: views, surfaces: lines }
}

fn pet_view(pet: &Pet, origin: &Rect, config: &SimConfig) -> Option<PetView> {
    let body = lifecycle_service::body_rect(pet, config);
    if !body.intersects(origin)
    {
        return None;
    }
    let (pose, outro) = match pet.footing
    {
        Footing::Held { .. } => (Pose::Held, false),
        // 솟아오르는 중과 내려오는 중의 그림이 다르다.
        Footing::Airborne { vy, .. } if vy < 0.0 => (Pose::Jump, false),
        Footing::Airborne { .. } => (Pose::Fall, false),
        Footing::Grounded { .. } => behavior_pose(pet.behavior),
    };
    Some(PetView {
        id: pet.id,
        name: None,
        name_visible: false,
        top_height: pet.species.top_height(config),
        species: species_view(pet.species),
        x: pet.x - origin.x,
        y: pet.y - origin.y,
        size: body.width,
        fur_color: pet.coat.color.rgb(),
        pattern: pattern_view(pet.coat.pattern),
        facing: pet.facing.sign(),
        pose,
        outro,
        speech: pet.speech.as_ref().map(|speech| speech.text.to_string()),
    })
}

/// 발판 위 행동의 자세와, 그 자세를 끝내는 마무리 동작 중인지를 반환한다.
fn behavior_pose(behavior: Behavior) -> (Pose, bool) {
    match behavior
    {
        Behavior::Idle => (Pose::Idle, false),
        Behavior::Walk => (Pose::Walk, false),
        Behavior::Run => (Pose::Run, false),
        Behavior::Petted => (Pose::Petted, false),
        Behavior::Fidget(fidget) => (fidget_pose(fidget), false),
        Behavior::Lounge(lounge) => (lounge_pose(lounge), false),
        Behavior::Outro(Outro::Petted) => (Pose::Petted, true),
        Behavior::Outro(Outro::Lounge(lounge)) => (lounge_pose(lounge), true),
        Behavior::Poked => (Pose::Poked, false),
        Behavior::Crouch(_) => (Pose::Crouch, false),
        Behavior::Land => (Pose::Land, false),
        Behavior::Leave { .. } => (Pose::Run, false),
        Behavior::Enter => (Pose::Walk, false),
    }
}

/// 종을 프론트엔드에 보낼 이름으로 바꾼다. 설정 창의 식구 목록도 같은 이름을 쓴다.
pub fn species_view(species: Species) -> SpeciesView {
    match species
    {
        Species::Rabbit => SpeciesView::Rabbit,
        Species::Maltese => SpeciesView::Maltese,
    }
}

fn lounge_pose(lounge: Lounge) -> Pose {
    match lounge
    {
        Lounge::Doze => Pose::Doze,
        Lounge::Sleep => Pose::Sleep,
        Lounge::Roll => Pose::Roll,
    }
}

fn fidget_pose(fidget: Fidget) -> Pose {
    match fidget
    {
        Fidget::Look => Pose::Look,
        Fidget::Sniff => Pose::Sniff,
        Fidget::Groom => Pose::Groom,
    }
}

fn pattern_view(pattern: CoatPattern) -> PatternView {
    match pattern
    {
        CoatPattern::Solid => PatternView::Solid,
        CoatPattern::Dutch => PatternView::Dutch,
        CoatPattern::Broken => PatternView::Broken,
    }
}

fn surface_views(surface: &Surface, origin: &Rect) -> Vec<SurfaceView> {
    if !origin.contains_y(surface.y)
    {
        return Vec::new();
    }
    let kind = match surface.key
    {
        SurfaceKey::Window(_) => SurfaceKind::Window,
        SurfaceKey::Ground(_) => SurfaceKind::Ground,
        SurfaceKey::Dock => SurfaceKind::Dock,
    };
    let screen = origin.horizontal_span();
    surface
        .spans
        .iter()
        .filter_map(|span| span.intersect(&screen))
        .map(|span: Span| SurfaceView { kind, x1: span.start - origin.x, x2: span.end - origin.x, y: surface.y - origin.y })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pet::model::coat::{Coat, CoatPattern, FurColor};
    use crate::pet::model::pet::{Facing, Launch};

    fn second_monitor() -> MonitorArea {
        MonitorArea { index: 1, bounds: Rect::new(1000.0, 0.0, 800.0, 600.0), work: Rect::new(1000.0, 0.0, 800.0, 600.0), scale: 1.0 }
    }

    fn pet_at(x: f64, y: f64) -> Pet {
        Pet {
            id: 1,
            species: Species::Rabbit,
            coat: Coat { color: FurColor::Blue, pattern: CoatPattern::Dutch },
            x,
            y,
            facing: Facing::Right,
            behavior: Behavior::Idle,
            behavior_left: 1.0,
            footing: Footing::Grounded { surface: SurfaceKey::Ground(1) },
            curiosity_cooldown: 0.0,
            departing: false,
            speech: None,
            attention_left: 0.0,
            plan: None,
            family_id: None,
        }
    }

    #[test]
    fn pet_is_converted_to_monitor_local_coordinates() {
        let snapshot = build(&[pet_at(1100.0, 500.0)], &[], &second_monitor(), &SimConfig::default(), false);
        assert_eq!(snapshot.pets.len(), 1);
        assert_eq!((snapshot.pets[0].x, snapshot.pets[0].y), (100.0, 500.0));
        assert_eq!(snapshot.pets[0].fur_color, FurColor::Blue.rgb());
        assert_eq!(snapshot.pets[0].pattern, PatternView::Dutch);
    }

    #[test]
    fn the_snapshot_names_the_species_so_the_overlay_picks_its_sprites() {
        let mut pet = pet_at(1100.0, 500.0);
        assert_eq!(build(std::slice::from_ref(&pet), &[], &second_monitor(), &SimConfig::default(), false).pets[0].species, SpeciesView::Rabbit);
        pet.species = Species::Maltese;
        assert_eq!(build(&[pet], &[], &second_monitor(), &SimConfig::default(), false).pets[0].species, SpeciesView::Maltese);
    }

    #[test]
    fn pet_on_other_monitor_is_skipped() {
        let snapshot = build(&[pet_at(300.0, 500.0)], &[], &second_monitor(), &SimConfig::default(), false);
        assert!(snapshot.pets.is_empty());
    }

    #[test]
    fn pet_crossing_monitor_border_is_drawn_on_both_sides() {
        let pet = pet_at(1005.0, 500.0);
        let snapshot = build(&[pet], &[], &second_monitor(), &SimConfig::default(), false);
        assert_eq!(snapshot.pets.len(), 1);
    }

    #[test]
    fn petted_pet_shows_the_petted_pose_while_on_the_ground() {
        let mut pet = pet_at(1100.0, 500.0);
        pet.behavior = Behavior::Petted;
        let snapshot = build(std::slice::from_ref(&pet), &[], &second_monitor(), &SimConfig::default(), false);
        assert_eq!(snapshot.pets[0].pose, Pose::Petted);
        pet.footing = Footing::Airborne { vx: 0.0, vy: 100.0 };
        let snapshot = build(&[pet], &[], &second_monitor(), &SimConfig::default(), false);
        assert_eq!(snapshot.pets[0].pose, Pose::Fall);
    }

    #[test]
    fn jumping_pet_shows_rising_and_falling_poses_around_the_leap() {
        let mut pet = pet_at(1100.0, 500.0);
        pet.behavior = Behavior::Crouch(Launch { vx: 100.0, vy: -600.0 });
        let pose = |pet: &Pet| build(std::slice::from_ref(pet), &[], &second_monitor(), &SimConfig::default(), false).pets[0].pose;
        assert_eq!(pose(&pet), Pose::Crouch);
        pet.footing = Footing::Airborne { vx: 100.0, vy: -600.0 };
        assert_eq!(pose(&pet), Pose::Jump);
        pet.footing = Footing::Airborne { vx: 100.0, vy: 0.0 };
        assert_eq!(pose(&pet), Pose::Fall);
        pet.footing = Footing::Grounded { surface: SurfaceKey::Ground(1) };
        pet.behavior = Behavior::Land;
        assert_eq!(pose(&pet), Pose::Land);
    }

    #[test]
    fn fidgeting_pet_shows_the_pose_of_its_fidget() {
        let mut pet = pet_at(1100.0, 500.0);
        for (fidget, pose) in [(Fidget::Look, Pose::Look), (Fidget::Sniff, Pose::Sniff), (Fidget::Groom, Pose::Groom)]
        {
            pet.behavior = Behavior::Fidget(fidget);
            let snapshot = build(std::slice::from_ref(&pet), &[], &second_monitor(), &SimConfig::default(), false);
            assert_eq!(snapshot.pets[0].pose, pose);
        }
    }

    #[test]
    fn lounging_pet_shows_its_pose_and_marks_getting_up_as_the_outro() {
        let mut pet = pet_at(1100.0, 500.0);
        for (lounge, pose) in [(Lounge::Doze, Pose::Doze), (Lounge::Sleep, Pose::Sleep), (Lounge::Roll, Pose::Roll)]
        {
            pet.behavior = Behavior::Lounge(lounge);
            let snapshot = build(std::slice::from_ref(&pet), &[], &second_monitor(), &SimConfig::default(), false);
            assert_eq!((snapshot.pets[0].pose, snapshot.pets[0].outro), (pose, false));
            pet.behavior = Behavior::Outro(Outro::Lounge(lounge));
            let snapshot = build(std::slice::from_ref(&pet), &[], &second_monitor(), &SimConfig::default(), false);
            assert_eq!((snapshot.pets[0].pose, snapshot.pets[0].outro), (pose, true));
        }
        pet.behavior = Behavior::Outro(Outro::Petted);
        let snapshot = build(&[pet], &[], &second_monitor(), &SimConfig::default(), false);
        assert_eq!((snapshot.pets[0].pose, snapshot.pets[0].outro), (Pose::Petted, true));
    }

    #[test]
    fn surfaces_are_hidden_unless_requested() {
        let surface = Surface { key: SurfaceKey::Window(3), y: 300.0, spans: vec![Span::new(1200.0, 1500.0)] };
        let hidden = build(&[], std::slice::from_ref(&surface), &second_monitor(), &SimConfig::default(), false);
        assert!(hidden.surfaces.is_empty());
        let shown = build(&[], &[surface], &second_monitor(), &SimConfig::default(), true);
        assert_eq!(shown.surfaces, vec![SurfaceView { kind: SurfaceKind::Window, x1: 200.0, x2: 500.0, y: 300.0 }]);
    }
}
