use gpui_kit::{
    FontWeight, IntoElement, ParentElement, Pixels, SharedString, Styled, div, linear_color_stop,
    linear_gradient, rgb, white,
};

/// A Contacts-style monogram: a grey gradient disc with white initials.
pub fn avatar(initials: SharedString, size: Pixels) -> impl IntoElement {
    div()
        .size(size)
        .flex_none()
        .rounded_full()
        .bg(linear_gradient(
            180.,
            linear_color_stop(rgb(0xa5abb8), 0.),
            linear_color_stop(rgb(0x858994), 1.),
        ))
        .flex()
        .items_center()
        .justify_center()
        .text_color(white())
        .text_size(size * 0.4)
        .font_weight(FontWeight::MEDIUM)
        .child(initials)
}

/// A contact's photo in the same disc, cropped to fill it; the monogram
/// when there is none.
pub fn avatar_or_photo(
    initials: SharedString,
    photo: Option<std::sync::Arc<gpui_kit::Image>>,
    size: Pixels,
) -> gpui_kit::AnyElement {
    use gpui_kit::{ObjectFit, ParentElement, StyledImage, img};
    match photo {
        // On the monogram's disc, so a logo with a transparent background
        // still reads as a contact picture.
        Some(image) => gpui_kit::div()
            .size(size)
            .flex_none()
            .rounded_full()
            .overflow_hidden()
            .bg(linear_gradient(
                180.,
                linear_color_stop(rgb(0xa5abb8), 0.),
                linear_color_stop(rgb(0x858994), 1.),
            ))
            .child(img(image).size(size).rounded_full().object_fit(ObjectFit::Cover))
            .into_any_element(),
        None => avatar(initials, size).into_any_element(),
    }
}
