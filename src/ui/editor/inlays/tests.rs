use super::*;

#[test]
fn pointer_and_caret_use_source_positions_across_hints_and_horizontal_scrolling() {
    let label = |source_x, width| Label {
        source_x,
        width,
        paragraph: Paragraph::default(),
    };
    let geometry = Geometry {
        rows: vec![Row {
            line: 5,
            y: 20.,
            height: 18.,
            labels: vec![label(12., 10.), label(12., 8.), label(30., 14.)],
        }],
        pan: 4.,
    };
    for (display, source) in [
        (7., 11.),
        (8., 12.),
        (16., 12.),
        (24., 12.),
        (27., 13.),
        (46., 30.),
        (59., 31.),
    ] {
        assert_eq!(geometry.source(Point::new(display, 24.)).x, source);
    }
    for source in [0., 11., 12., 18., 30., 45.] {
        let display = geometry.visual_x(5, source);
        assert_eq!(geometry.source(Point::new(display, 23.)).x, source);
    }
    assert_eq!(geometry.source(Point::new(18., 38.)).x, 22.);
    assert_eq!(geometry.visual_x(4, 22.), 18.);
}
