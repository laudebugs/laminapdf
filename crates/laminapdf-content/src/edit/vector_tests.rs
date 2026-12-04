use laminapdf_cos::Limits;
use laminapdf_model::{Matrix, PageFrame, PointPt, Rotation, UserSpaceRect};

use super::super::{ContentObject, ContentObjectId, ContentOps, ContentOwner, EncodedPart};
use super::{Brush, PaintChange, PaintColour, VectorPath, VectorSegment};
use crate::state::{ColorSpace, CurrentColor, GraphicsState};

/// A US Letter page, unturned: page space is user space with y flipped.
fn frame() -> PageFrame {
    PageFrame::new(UserSpaceRect::from_corners(0.0, 0.0, 612.0, 792.0), Rotation::None, 1.0)
}

fn ir_in(content: &[u8], state: &GraphicsState) -> ContentOps {
    let owner = ContentOwner::Page("p3.0".parse().unwrap());
    let mut ops = ContentOps::from_parts(owner, vec![(None, content.to_vec())], &Limits::default()).unwrap();
    for object in &mut ops.objects {
        object.state = Some(Box::new(state.clone()));
        object.end_state = Some(Box::new(state.clone()));
    }
    ops
}

fn ir(content: &[u8]) -> ContentOps {
    ir_in(content, &GraphicsState::default())
}

fn written(ops: &ContentOps) -> String {
    let encoded = ops.encode_every_part();
    let parts: Vec<&[u8]> = encoded.parts.iter().filter_map(EncodedPart::bytes).collect();
    String::from_utf8(parts.join(&b'\n')).unwrap()
}

fn first(ops: &ContentOps) -> ContentObjectId {
    ops.objects()[0].id()
}

fn at(x: f64, y: f64) -> PointPt {
    PointPt::from_points(x, y)
}

#[test]
fn a_rectangle_should_read_as_four_corners_and_a_close_in_page_space() {
    let ops = ir(b"10 20 30 40 re f");
    let path = ops.path(first(&ops), &frame()).unwrap();
    // User space has y up from the page's bottom; page space is measured down from the top.
    assert_eq!(
        path.segments(),
        [
            VectorSegment::MoveTo(at(10.0, 772.0)),
            VectorSegment::LineTo(at(40.0, 772.0)),
            VectorSegment::LineTo(at(40.0, 732.0)),
            VectorSegment::LineTo(at(10.0, 732.0)),
            VectorSegment::Close,
        ]
    );
}

#[test]
fn the_v_and_y_curves_should_read_with_their_implied_control_points() {
    let ops = ir(b"0 0 m 10 10 20 0 v 30 30 40 0 y S");
    let path = ops.path(first(&ops), &frame()).unwrap();
    assert_eq!(
        path.segments()[1..],
        [
            VectorSegment::CurveTo {
                c1: at(0.0, 792.0),
                c2: at(10.0, 782.0),
                to: at(20.0, 792.0)
            },
            VectorSegment::CurveTo {
                c1: at(30.0, 762.0),
                c2: at(40.0, 792.0),
                to: at(40.0, 792.0)
            },
        ]
    );
}

#[test]
fn editing_a_path_should_keep_its_painting_operator_and_write_the_points_in_object_space() {
    let state = GraphicsState {
        ctm: Matrix::scale(2.0, 2.0),
        ..GraphicsState::default()
    };
    let mut ops = ir_in(b"0 0 m 5 5 l S", &state);
    let moved = VectorPath::new(vec![
        VectorSegment::MoveTo(at(0.0, 792.0)),
        VectorSegment::LineTo(at(20.0, 772.0)),
    ])
    .unwrap();
    ops.edit_path(first(&ops), &moved, &frame()).unwrap();
    // The object's space is scaled 2×, so 20 points of page are 10 units of it.
    assert_eq!(written(&ops), "0 0 m\n10 10 l\nS\n");
}

#[test]
fn editing_a_path_should_follow_the_cm_an_earlier_edit_wrapped_around_it() {
    let mut ops = ir(b"0 0 10 10 re f");
    ops.transform(first(&ops), &Matrix::translate(100.0, 0.0), &frame())
        .unwrap();
    let before = ops.path(first(&ops), &frame()).unwrap();
    assert_eq!(before.segments()[0], VectorSegment::MoveTo(at(100.0, 792.0)));
    ops.edit_path(first(&ops), &before, &frame()).unwrap();
    // The same points go back where they were: the `cm` is undone on the way out.
    assert_eq!(ops.path(first(&ops), &frame()).unwrap(), before);
}

#[test]
fn a_path_that_clips_should_keep_its_clip_when_its_points_change() {
    let mut ops = ir(b"0 0 10 10 re W n");
    let wider = VectorPath::new(vec![
        VectorSegment::MoveTo(at(0.0, 792.0)),
        VectorSegment::LineTo(at(50.0, 792.0)),
        VectorSegment::LineTo(at(50.0, 782.0)),
        VectorSegment::Close,
    ])
    .unwrap();
    ops.edit_path(first(&ops), &wider, &frame()).unwrap();
    assert_eq!(written(&ops), "0 0 m\n50 0 l\n50 10 l\nh\nW\nn\n");
}

#[test]
fn a_path_without_a_starting_point_or_with_a_nan_should_not_exist() {
    assert!(VectorPath::new(Vec::new()).is_none());
    assert!(VectorPath::new(vec![VectorSegment::LineTo(at(1.0, 1.0))]).is_none());
    assert!(VectorPath::new(vec![VectorSegment::MoveTo(at(f64::NAN, 1.0))]).is_none());
}

fn red_fill() -> GraphicsState {
    GraphicsState {
        fill: CurrentColor {
            space: ColorSpace::DeviceRgb,
            components: vec![1.0, 0.0, 0.0],
            pattern: None,
        },
        ..GraphicsState::default()
    }
}

#[test]
fn the_paint_of_an_object_should_read_from_its_state_and_painting_operator() {
    let ops = ir_in(b"0 0 10 10 re f", &red_fill());
    let paint = ops.paint(first(&ops), &frame()).unwrap();
    assert_eq!(paint.fill, Brush::Colour(PaintColour::Rgb(1.0, 0.0, 0.0)));
    assert_eq!(paint.stroke, Brush::Unpainted);
}

#[test]
fn setting_the_fill_should_wrap_the_object_in_a_q_with_the_new_colour_before_its_points() {
    let mut ops = ir_in(b"0 0 10 10 re f", &red_fill());
    let change = PaintChange::default().with_fill(Some(PaintColour::Rgb(0.0, 0.0, 1.0)));
    ops.set_paint(first(&ops), &change, &frame()).unwrap();
    assert_eq!(written(&ops), "q\n0 0 1 rg\n0 0 10 10 re\nf\nQ\n");
}

#[test]
fn giving_a_stroke_to_a_filled_path_should_paint_with_both() {
    let mut ops = ir(b"0 0 10 10 re f*");
    let change = PaintChange::default()
        .with_stroke(Some(PaintColour::Gray(0.0)))
        .with_line_width(2.0);
    ops.set_paint(first(&ops), &change, &frame()).unwrap();
    assert_eq!(written(&ops), "q\n0 G\n2 w\n0 0 10 10 re\nB*\nQ\n");
}

#[test]
fn taking_the_fill_away_from_a_filled_and_stroked_path_should_leave_the_stroke() {
    let mut ops = ir(b"0 0 10 10 re b");
    ops.set_paint(first(&ops), &PaintChange::default().with_fill(None), &frame())
        .unwrap();
    assert!(written(&ops).ends_with("re\ns\nQ\n"), "{}", written(&ops));
}

#[test]
fn taking_both_away_should_end_the_path_with_n() {
    let mut ops = ir(b"0 0 10 10 re B");
    let change = PaintChange::default().with_fill(None).with_stroke(None);
    ops.set_paint(first(&ops), &change, &frame()).unwrap();
    assert!(written(&ops).ends_with("re\nn\nQ\n"), "{}", written(&ops));
}

#[test]
fn a_line_width_in_page_points_should_be_written_in_the_objects_own_scale() {
    let state = GraphicsState {
        ctm: Matrix::scale(2.0, 2.0),
        ..GraphicsState::default()
    };
    let mut ops = ir_in(b"0 0 m 5 5 l S", &state);
    ops.set_paint(first(&ops), &PaintChange::default().with_line_width(3.0), &frame())
        .unwrap();
    assert!(written(&ops).contains("1.5 w"), "{}", written(&ops));
}

#[test]
fn a_second_paint_change_should_win_over_the_first() {
    let mut ops = ir(b"0 0 10 10 re f");
    let first_id = first(&ops);
    ops.set_paint(
        first_id,
        &PaintChange::default().with_fill(Some(PaintColour::Gray(0.2))),
        &frame(),
    )
    .unwrap();
    ops.set_paint(
        first_id,
        &PaintChange::default().with_fill(Some(PaintColour::Gray(0.8))),
        &frame(),
    )
    .unwrap();
    let text = written(&ops);
    assert!(text.find("0.2 g").unwrap() < text.find("0.8 g").unwrap(), "{text}");
}

#[test]
fn an_object_that_clips_should_not_take_a_paint_change() {
    let mut ops = ir(b"0 0 10 10 re W f");
    let result = ops.set_paint(first(&ops), &PaintChange::default().with_fill(None), &frame());
    assert_eq!(result, Err(super::NotEditable::ClippingPath));
}

#[test]
fn clipping_an_object_to_a_path_should_wrap_it_in_the_clip() {
    let mut ops = ir(b"0 0 10 10 re f");
    let clip = VectorPath::new(vec![
        VectorSegment::MoveTo(at(0.0, 792.0)),
        VectorSegment::LineTo(at(5.0, 792.0)),
        VectorSegment::LineTo(at(5.0, 787.0)),
        VectorSegment::Close,
    ])
    .unwrap();
    ops.set_clip(first(&ops), &clip, &frame()).unwrap();
    assert_eq!(written(&ops), "q\n0 0 m\n5 0 l\n5 5 l\nh\nW\nn\n0 0 10 10 re\nf\nQ\n");
}

#[test]
fn the_clips_around_an_object_should_be_found_and_released_without_touching_its_paint() {
    let mut ops = ir(b"q 0 0 100 100 re W n 1 0 0 rg 10 10 20 20 re f Q 40 40 5 5 re f");
    let ids: Vec<_> = ops.objects().iter().map(ContentObject::id).collect();
    assert_eq!(ops.clipping_objects(ids[1]), [ids[0]]);
    // The object after the block isn't clipped by it.
    assert_eq!(ops.clipping_objects(ids[2]), []);
    ops.release_clips(&ops.clipping_objects(ids[1])).unwrap();
    assert_eq!(
        written(&ops),
        "q 0 0 100 100 re\nn\n 1 0 0 rg 10 10 20 20 re f Q 40 40 5 5 re f"
    );
}

#[test]
fn a_clipping_path_should_name_itself_as_its_clip() {
    let ops = ir(b"0 0 10 10 re W n");
    let id = first(&ops);
    assert_eq!(ops.clipping_objects(id), [id]);
}

#[test]
fn drawing_without_the_soft_mask_should_wrap_the_object_in_a_graphics_state() {
    let mut ops = ir(b"0 0 10 10 re f");
    ops.set_no_soft_mask(first(&ops), "GSnone".into()).unwrap();
    assert_eq!(written(&ops), "q\n/GSnone gs\n0 0 10 10 re\nf\nQ\n");
}
