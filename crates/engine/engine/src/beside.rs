//! An edit made while a gesture is under way, apart from the gesture: what it changed, on the
//! presentation without the gesture ([`crate::DocState::step_under_gesture`]).

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use kition_slide_model::{Shape, ShapeId, ShapeKind, Slide, SlideFile, walk};

/// `without` (the presentation without the gesture) with what an edit changed that was made on `with`
/// (the same with the gesture in it) and left `after`. `None` when the two changed the same thing, an
/// object or a field of a slide, or when the edit names an object the gesture made (a comment on the
/// copy that is dragged): the edit is not apart from the gesture then.
pub(crate) fn carried(with: &SlideFile, after: &SlideFile, without: &SlideFile) -> Option<SlideFile> {
    // A gesture changes the slides, the masters and their layouts, and gives ids; the rest is the edit's.
    // The document's id and how it is viewed are no content.
    let rest = |p: &SlideFile| SlideFile { slides: Vec::new(), masters: Vec::new(), next_id: 0, doc_id: None, view_props: None, ..p.clone() };
    if rest(with) != rest(without) {
        return None;
    }
    let slides = listed(&with.slides, &after.slides, &without.slides, |slide| slide.id.0, slide)?;
    let masters = listed(&with.masters, &after.masters, &without.masters, |master| master.id.0, |_, _, _| None)?;
    Some(SlideFile { slides, masters, ..after.clone() })
}

fn same<T: PartialEq>(a: &Arc<T>, b: &Arc<T>) -> bool {
    Arc::ptr_eq(a, b) || a == b
}

/// [`carried`] for a list; `both` is an item that the gesture and the edit changed.
fn listed<T: PartialEq>(
    with: &[Arc<T>],
    after: &[Arc<T>],
    without: &[Arc<T>],
    id: impl Fn(&T) -> u32,
    both: impl Fn(&T, &T, &T) -> Option<T>,
) -> Option<Vec<Arc<T>>> {
    if with.len() != without.len() || with.iter().zip(without).any(|(a, b)| id(a) != id(b)) {
        return None;
    }
    let made: HashMap<u32, &Arc<T>> = after.iter().map(|item| (id(item), item)).collect();
    // What the edit took away held nothing of the gesture.
    if with.iter().zip(without).any(|(a, b)| !same(a, b) && !made.contains_key(&id(a))) {
        return None;
    }
    let held: HashMap<u32, (&Arc<T>, &Arc<T>)> = with.iter().zip(without).map(|pair| (id(pair.0), pair)).collect();
    let item = |made: &Arc<T>| match held.get(&id(made)) {
        Some((with, without)) if same(with, made) => Some(Arc::clone(without)),
        Some((with, without)) if !same(with, without) => both(with, made, without).map(Arc::new),
        _ => Some(Arc::clone(made)),
    };
    after.iter().map(item).collect()
}

fn slide(with: &Slide, after: &Slide, without: &Slide) -> Option<Slide> {
    let bare = |slide: &Slide| Slide { shapes: Vec::new(), ..slide.clone() };
    let (held, made, was) = (bare(with), bare(after), bare(without));
    let slide = if held == was {
        made
    } else if held == made {
        was
    } else {
        return None;
    };
    let slide = Slide { shapes: shapes(&with.shapes, &after.shapes, &without.shapes)?, ..slide };
    let (held, was) = (ids(with), ids(without));
    let of_the_gesture = |id: &ShapeId| held.contains(id) && !was.contains(id);
    (!named(&slide).iter().any(of_the_gesture)).then_some(slide)
}

fn ids(slide: &Slide) -> HashSet<ShapeId> {
    let mut ids = HashSet::new();
    walk(&slide.shapes, &mut |shape, _| {
        ids.insert(shape.id);
    });
    ids
}

/// The objects that `slide` names: what its comments, its animations and its connectors are on.
fn named(slide: &Slide) -> Vec<ShapeId> {
    let mut named: Vec<ShapeId> = slide.comments.iter().filter_map(|comment| comment.shape).collect();
    named.extend(slide.animations.iter().flat_map(|animation| [Some(animation.shape), animation.trigger]).flatten());
    named.extend(slide.timing.iter().flat_map(|timing| &timing.targets).map(|target| target.shape));
    walk(&slide.shapes, &mut |shape, _| {
        if let ShapeKind::Connector { start, end } = &shape.kind {
            named.extend([start, end].into_iter().flatten().map(|end| end.shape));
        }
    });
    named
}

/// [`carried`] for the objects of a slide, a group being one object.
fn shapes(with: &[Shape], after: &[Shape], without: &[Shape]) -> Option<Vec<Shape>> {
    let by_id = |shapes: &'_ [Shape]| -> HashMap<ShapeId, usize> { shapes.iter().enumerate().map(|(at, shape)| (shape.id, at)).collect() };
    let (in_with, in_after, in_without) = (by_id(with), by_id(after), by_id(without));
    let of = |shapes: &'_ [Shape], places: &HashMap<ShapeId, usize>, id: ShapeId| places.get(&id).and_then(|at| shapes.get(*at)).cloned();
    let made = |id: ShapeId| of(with, &in_with, id) != of(after, &in_after, id);
    let moved = |id: ShapeId| of(with, &in_with, id) != of(without, &in_without, id);
    if with.iter().chain(after).any(|shape| made(shape.id) && moved(shape.id)) {
        return None;
    }
    // One that puts the objects in another order is about all of them.
    let order = |shapes: &[Shape], others: &HashMap<ShapeId, usize>| -> Vec<ShapeId> {
        shapes.iter().map(|shape| shape.id).filter(|id| others.contains_key(id)).collect()
    };
    if order(with, &in_after) != order(after, &in_with) {
        return None;
    }
    let mut out: Vec<Shape> = without
        .iter()
        .filter(|shape| in_after.contains_key(&shape.id) || !in_with.contains_key(&shape.id))
        .map(|shape| made(shape.id).then(|| of(after, &in_after, shape.id)).flatten().unwrap_or_else(|| shape.clone()))
        .collect();
    // A new one goes above the one it is above.
    for (at, shape) in after.iter().enumerate().filter(|(_, shape)| !in_with.contains_key(&shape.id)) {
        let under = after.iter().take(at).rev().find_map(|below| out.iter().position(|kept| kept.id == below.id));
        out.insert(under.map_or(0, |under| under + 1), shape.clone());
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use kition_slide_model::{Comment, defaults};

    use super::*;

    fn deck(shapes: &[(u32, &str)]) -> SlideFile {
        let mut p = defaults::new_slide_file(None);
        let shapes = shapes.iter().map(|(id, name)| Shape { id: ShapeId(*id), name: (*name).to_owned(), ..Default::default() }).collect();
        Arc::make_mut(&mut p.slides[0]).shapes = shapes;
        p
    }

    fn names(p: &SlideFile) -> Vec<&str> {
        p.slides[0].shapes.iter().map(|shape| shape.name.as_str()).collect()
    }

    #[test]
    fn an_edit_of_other_things_leaves_the_gesture_out() {
        let without = deck(&[(1, "a"), (2, "b"), (3, "c")]);
        // The gesture changes 2 and makes 9.
        let with = deck(&[(1, "a"), (2, "moved"), (3, "c"), (9, "copy")]);
        // The edit changes 1, takes 3 away and makes 10 on top.
        let mut after = deck(&[(1, "bold"), (2, "moved"), (9, "copy"), (10, "new")]);
        Arc::make_mut(&mut after.slides[0]).comments.push(Comment { text: "Said".into(), ..Default::default() });
        after.next_id = 77;
        let own = carried(&with, &after, &without).unwrap();
        assert_eq!(names(&own), ["bold", "b", "new"]);
        assert_eq!((own.slides[0].comments.len(), own.next_id), (1, 77));
        assert_eq!(names(&carried(&with, &with, &without).unwrap()), ["a", "b", "c"], "an edit that changes nothing");
    }

    #[test]
    fn an_edit_of_what_the_gesture_changes_is_not_apart() {
        let without = deck(&[(1, "a"), (2, "b")]);
        let with = deck(&[(1, "a"), (2, "moved")]);
        for after in [deck(&[(1, "a"), (2, "bold")]), deck(&[(1, "a")]), deck(&[(2, "moved"), (1, "a")])] {
            assert!(carried(&with, &after, &without).is_none(), "{:?}", names(&after));
        }
        let mut copied = with.clone();
        Arc::make_mut(&mut copied.slides[0]).shapes.push(Shape { id: ShapeId(9), ..Default::default() });
        let comment_on = |id: u32| {
            let mut after = copied.clone();
            Arc::make_mut(&mut after.slides[0]).comments.push(Comment { shape: Some(ShapeId(id)), ..Default::default() });
            carried(&copied, &after, &without)
        };
        assert!(comment_on(9).is_none(), "on an object the gesture made");
        assert!(comment_on(1).is_some(), "on another one");
        let mut gone = with.clone();
        gone.slides.clear();
        assert!(carried(&with, &gone, &without).is_none(), "its slide");
    }
}
