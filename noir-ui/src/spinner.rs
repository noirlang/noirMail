use std::time::Duration;

use gpui_kit::{
    Animation, AnimationExt, Hsla, IntoElement, Pixels, Styled, Transformation, percentage, svg,
};

/// The indeterminate progress spinner.
pub fn spinner(size: Pixels, color: Hsla) -> impl IntoElement {
    svg()
        .path("icons/loader-circle.svg")
        .size(size)
        .flex_none()
        .text_color(color)
        .with_animation(
            "spinner",
            Animation::new(Duration::from_millis(900)).repeat(),
            |svg, delta| svg.with_transformation(Transformation::rotate(percentage(delta))),
        )
}
