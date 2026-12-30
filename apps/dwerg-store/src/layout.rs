use dwerg_store::{App as Entry, Block, Icon as Artwork, Screenshot};
use nd::{native::Role, prelude::*};

use crate::jpeg_xl;

#[derive(Clone, Copy)]
pub(crate) struct Layout {
    pub narrow: bool,
    pub width: f32,
    pub height: f32,
    pub margin: f32,
}

#[test]
fn horizontal_rows_reach_both_pane_edges_even_when_content_is_capped() {
    for (width, cap, margin) in [(360., 1280., 16.), (1040., 1280., 32.), (1690., 1280., 205.), (1690., 1320., 185.)] {
        let layout = Layout::new(width, 760., cap);
        assert!((layout.margin - margin).abs() < f32::EPSILON);
        assert!((layout.width + 2. * layout.margin - width).abs() < f32::EPSILON);
    }
}

impl Layout {
    pub fn new(viewport: f32, height: f32, cap: f32) -> Self {
        let narrow = viewport < 660.;
        let margin = if narrow { 16. } else { 32. };
        let width = (viewport - margin * 2.).clamp(0., cap);
        Self { narrow, height, width, margin: (viewport - width) / 2. }
    }

    pub fn featured_height(self) -> f32 {
        if self.narrow { 372. } else { (self.width * 0.30).clamp(256., 364.) }
    }

    pub fn preview(self) -> (f32, f32, f32) {
        let padding = if self.narrow { 16. } else { 28. };
        let available = self.width - 2. * padding - 8.;
        if self.narrow {
            (padding, available, 176.)
        } else {
            (padding, available * 0.54, self.featured_height() - 8. - 2. * padding)
        }
    }
}

pub(crate) fn page(scroll: Div, layout: Layout, content: impl IntoElement, restore: Option<f32>, cx: &App) -> Div {
    let surface = cx.theme().surface.base;
    let edge = |top: bool| {
        let shade = gpui::linear_gradient(
            if top { 180. } else { 0. },
            gpui::linear_color_stop(surface, 0.),
            gpui::linear_color_stop(surface.opacity(0.), 1.),
        );
        let band = div().absolute().left_0().right_0().h(px(16.)).bg(shade);
        if top { band.top_0() } else { band.bottom_0() }
    };
    // Revealing the last visible pixel from the top restores the old scroll position.
    let inside = v_flex()
        .id("page-origin")
        .relative()
        .children(
            restore.map(|position| div().id("scroll-position").absolute().top(px(position)).left_0().size(px(1.))),
        )
        .w_full()
        .flex_none()
        .px(px(layout.margin))
        .py(px(28.))
        .child(v_flex().w(px(layout.width)).mx_auto().child(content));
    div()
        .relative()
        .flex_1()
        .min_h_0()
        .w_full()
        .child(scroll.size_full().overflow_y_scroll().child(inside))
        .child(edge(true))
        .child(edge(false))
}

pub(crate) fn shelf_edges(content: impl IntoElement, margin: f32, cx: &App) -> Div {
    let edge = |left: bool| {
        let surface = cx.theme().surface.base;
        let shade = gpui::linear_gradient(
            if left { 90. } else { 270. },
            gpui::linear_color_stop(surface, 0.),
            gpui::linear_color_stop(surface.opacity(0.), 1.),
        );
        let band = div().absolute().top_0().bottom_0().w(px(14.)).bg(shade);
        if left { band.left(px(-margin)) } else { band.right(px(-margin)) }
    };
    v_flex().relative().w_full().child(content).child(edge(true)).child(edge(false))
}

pub(crate) fn surface_box(cx: &App) -> Div {
    let theme = cx.theme();
    v_flex()
        .w_full()
        .flex_none()
        .rounded(px(14.))
        .bg(theme.surface.raised)
        .shadow(nd_adwaita::shadow::boxed(theme.widget.shadow))
}

pub(crate) fn section(name: impl Into<SharedString>) -> Div {
    let name = name.into();
    v_flex()
        .w_full()
        .flex_none()
        .gap(px(12.))
        .role(Role::Group, name.clone())
        .child(text(name).font_weight(FontWeight::BOLD).text_size(px(18.)))
}

fn icon_file(path: &std::path::Path, side: u32) -> ImageSource {
    if !path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("jxl")) {
        return ImageSource::path(path);
    }
    let file = path.to_owned();
    ImageSource::drawn(format!("icon:{}:{side}", file.display()), (side, side), move |w, h| {
        let icon = jpeg_xl::decode(&file)?;
        Ok(icon.resize_exact(w, h, image::imageops::FilterType::Triangle).into_rgba8().into_raw())
    })
}

#[test]
#[allow(clippy::unwrap_used, clippy::panic, reason = "a missing fixture fails this test")]
fn jpeg_xl_is_decoded_at_display_scale() {
    let path = std::path::Path::new("tests/pictures/red-blue.jxl");
    let ImageSource::Drawn(icon) = icon_file(path, 44) else { panic!("no JPEG XL decoder") };
    let rgba = (icon.draw)(88, 88).unwrap();
    assert_eq!(rgba.len(), 88 * 88 * 4);
    assert_ne!(rgba[..4], rgba[rgba.len() - 4..]);
}

pub(crate) fn note(line: impl Into<SharedString>, cx: &App) -> AnyElement {
    text(line).text_size(px(13.)).text_color(cx.theme().text.secondary).into_any_element()
}

fn app_image(app: &Entry, side: u32, fallback_icon: bool) -> Option<AnyElement> {
    let art = match &app.icon {
        Some(Artwork::File(path)) => Some(icon_file(path, side)),
        Some(Artwork::Web(url)) => Some(ImageSource::url(url.clone())),
        Some(Artwork::Named(name)) if !fallback_icon => nd_icons::themed(name, side, 1).map(|p| icon_file(&p, side)),
        Some(Artwork::Named(name)) => nd_icons::app_icon(name, side, 1).map(|p| icon_file(&p, side)),
        None => None,
    };
    let side = side as f32;
    art.map(|source| image(source).still().contain().size(px(side)).flex_none().into_any_element())
}

pub(crate) fn artwork(app: &Entry, side: u32, cx: &App) -> AnyElement {
    if let Some(art) = app_image(app, side, true) {
        return art;
    }
    let side = side as f32;
    let fallback = match app.categories.first().map(String::as_str) {
        Some("Network") => Icon::Globe,
        Some("AudioVideo" | "Audio" | "Music") => Icon::from_name("music").unwrap_or(Icon::Image),
        Some("Graphics") => Icon::Image,
        _ => Icon::symbolic("package-x-generic-symbolic", Icon::Image),
    };
    h_flex()
        .size(px(side))
        .flex_none()
        .items_center()
        .justify_center()
        .child(icon(fallback, side * 0.8).text_color(cx.theme().accent))
        .into_any_element()
}

pub(crate) fn identity(app: &Entry, large: bool, cx: &App) -> Div {
    app_label(app, large, true, cx)
}

pub(crate) fn app_label(app: &Entry, large: bool, fallback_icon: bool, cx: &App) -> Div {
    let side = if large { 72 } else { 44 };
    let art = if fallback_icon { Some(artwork(app, side, cx)) } else { app_image(app, side, false) };
    let title = text(app.name.clone()).font_weight(FontWeight::BOLD).text_size(px(if large { 26. } else { 15. }));
    let words = v_flex()
        .min_w_0()
        .flex_1()
        .gap(px(4.))
        .child(title)
        .when(!app.summary.is_empty(), |d| d.child(note(app.summary.clone(), cx)));
    h_flex().items_center().gap(px(14.)).children(art).child(words)
}

// A plain string can name a local file. Catalogue pictures are always fetched.
fn source_of(shot: &Screenshot, width: f32, scale: f32) -> Option<(ImageSource, &dwerg_store::Image)> {
    let picture = shot.at_least((width * scale).ceil() as u32)?;
    Some((ImageSource::url(picture.url.clone()), picture))
}

#[test]
fn a_picture_of_a_catalog_is_never_read_as_a_file() {
    for url in ["/dev/zero", "file:///etc/hostname", "data:image/png;base64,iVBORw0KGgo=", "https://example.org/1.png"]
    {
        let images = vec![dwerg_store::Image { url: url.into(), width: 0, height: 0 }];
        let source = source_of(&Screenshot { caption: None, images }, 100., 2.).map(|it| it.0);
        assert_eq!(source, Some(ImageSource::Url(url.into())));
    }
}

pub(crate) fn picture_size(source: &dwerg_store::Image, width: f32, height: f32) -> (f32, f32) {
    if source.width > 0 && source.height > 0 {
        let aspect = source.width as f32 / source.height as f32;
        (width.min(height * aspect), height.min(width / aspect))
    } else {
        (width, height)
    }
}

pub(crate) fn picture_at(
    shot: &Screenshot,
    name: &str,
    width: f32,
    height: f32,
    scale: f32,
) -> Option<nd::components::Image> {
    let (display_width, _) = picture_size(shot.images.first()?, width, height);
    let (source, picture) = source_of(shot, display_width, scale)?;
    let alt = shot.caption.clone().unwrap_or_else(|| format!("{name} screenshot"));
    // Both sides must be definite or GPUI uses the picture's natural aspect for the placeholder.
    let (w, h) = picture_size(picture, width, height);
    Some(image(source).alt(alt).still().contain().w(px(w)).h(px(h)).flex_none().rounded(px(10.)))
}

pub(crate) fn paragraphs(blocks: &[Block]) -> Div {
    let mut list = v_flex().gap(px(8.)).w_full().max_w(px(620.));
    for block in blocks {
        match block {
            Block::Paragraph(line) => list = list.child(label(line.clone()).wraps().selectable()),
            Block::List { ordered, items } => {
                for (i, line) in items.iter().enumerate() {
                    let mark = if *ordered { format!("{}.", i + 1) } else { "•".into() };
                    list = list.child(label(format!("{mark}  {line}")).wraps().selectable());
                }
            }
        }
    }
    list
}
