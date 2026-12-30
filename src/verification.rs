//! The visual fixtures are generated from an in-memory test page. No screen capture.
use super::*;
use geom::*;
use paint::*;
use std::path::Path;
use win::*;

pub(crate) fn sample() -> Dib {
    let mut tile = Dib::new(1160, 724).unwrap();
    tile.rect(tile.area(), 0xe9efed, 0.);
    for y in 0..724 {
        let t = y as u32 * 25 / 724;
        tile.rect(r(0, y, 1160, 1), 0xedf4f2 - t * 0x010101, 0.);
    }
    tile.panel(r(124, 78, 912, 558));
    tile.text(
        r(170, 121, 410, 56),
        "周三的日程",
        32,
        0x1c3230,
        true,
        DT_LEFT,
    );
    tile.text(
        r(170, 178, 480, 37),
        "12 月 30 日    ·    共 3 项安排",
        17,
        0x697d7a,
        false,
        DT_LEFT,
    );
    tile.round(r(882, 133, 106, 40), 20., 0xdef3eb, 255);
    tile.label(r(882, 133, 106, 40), "工作日历", 16, 0x0c7250);
    for (i, (time, title, detail, c)) in [
        ("09:30", "产品体验会", "三楼会议室   ·   45 分钟", 0x2c987c),
        ("14:00", "设计评审", "线上会议   ·   60 分钟", 0xe58a47),
        ("16:30", "整理本周记录", "个人安排   ·   30 分钟", 0x587ac9),
    ]
    .iter()
    .enumerate()
    {
        let y = 236 + i as i32 * 116;
        tile.rect(r(170, y, 818, 1), 0xdee7e3, 0.);
        tile.text(r(170, y + 34, 122, 45), time, 23, 0x334644, true, DT_LEFT);
        tile.round(r(309, y + 28, 5, 60), 2., *c, 255);
        tile.text(r(344, y + 24, 390, 37), title, 22, 0x1b3330, true, DT_LEFT);
        tile.text(
            r(344, y + 62, 390, 32),
            detail,
            16,
            0x718381,
            false,
            DT_LEFT,
        );
    }
    tile
}
fn fixture() -> editor::Editor {
    let t = sample();
    editor::Editor::new(
        t,
        r(0, 0, 1160, 724),
        vec![r(124, 78, 912, 558)],
        p(378, 230),
        None,
    )
    .unwrap()
}
pub(crate) fn write(name: &str, f: &Frame) {
    if let Some(dir) = std::env::var_os("HIGLO_CAPTURE_FIXTURES") {
        let dir = Path::new(&dir);
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(dir.join(name), f.encode_png().unwrap()).unwrap();
    }
}
#[test]
fn preview_and_export() {
    let mut ed = fixture();
    ed.render();
    let area = ed.base.area();
    write("hover.png", &ed.canvas.extract(area).unwrap());
    ed.sel = Some(r(145, 101, 869, 385));
    ed.tool = Some(Tool::Arrow);
    ed.pos = p(738, 380);
    ed.marks.push(Mark {
        tool: Tool::Box,
        points: vec![p(155, 378), p(539, 463)],
        color: COLORS[0],
        weight: 3,
        text: String::new(),
        face: 0,
        style: Default::default(),
        filled: false,
    });
    ed.marks.push(Mark {
        tool: Tool::Arrow,
        points: vec![p(738, 351), p(550, 410)],
        color: COLORS[0],
        weight: 3,
        text: String::new(),
        face: 0,
        style: Default::default(),
        filled: false,
    });
    ed.render();
    let view = ed.canvas.extract(area).unwrap();
    write("editor.png", &view);
    let out = ed.export().unwrap();
    assert_eq!(out.width(), 869);
    assert_eq!(out.height(), 385);
    let dib = image_dib(&out);
    assert_eq!(dib.len(), 40 + out.bgra.len());
    for (line, expected) in dib[40..]
        .as_chunks::<{ 869 * 4 }>()
        .0
        .iter()
        .rev()
        .zip(out.bgra.as_chunks::<{ 869 * 4 }>().0.iter())
    {
        assert_eq!(line, expected);
    }
    if let Some(dir) = std::env::var_os("HIGLO_CAPTURE_FIXTURES") {
        std::fs::write(Path::new(&dir).join("selection.dib"), dib).unwrap();
    }
    write("selection.png", &out);
    let png = out.encode_png().unwrap();
    let dec = crate::bitmap::decode_fixture(&png);
    assert_eq!(out.bgra, dec.bgra);
    let zone = r(380, 251, 340, 65);
    let sample = ed.base.extract(zone).unwrap();
    let crop = Dib::from_frame(&out)
        .unwrap()
        .extract(zone.by(-145, -101))
        .unwrap();
    assert_eq!(sample.bgra, crop.bgra);
    let red = &out.bgra[(289 * 869 + 394) * 4..][..3];
    assert!(red[2] > 200 && red[1] < 100);
}
#[test]
fn windows_chinese_ocr() {
    let mut d = Dib::new(710, 170).unwrap();
    d.rect(d.area(), WHITE, 0.);
    d.text(
        r(24, 12, 670, 62),
        concat!(env!("HIGLO_PRODUCT_NAME"), "  文字识别"),
        42,
        INK,
        true,
        DT_LEFT,
    );
    d.text(
        r(24, 89, 670, 72),
        "测试 13800138000",
        42,
        INK,
        false,
        DT_LEFT,
    );
    let f = d.extract(d.area()).unwrap();
    let out = ai::ocr(&f).unwrap();
    println!(
        "Windows OCR fixture: {:?}, masks: {:?}",
        out.text, out.sensitive
    );
    assert!(out.text.contains("文字识别"));
    assert!(!out.sensitive.is_empty());
}
#[test]
fn all_drawing_tools_change_pixels() {
    for t in [
        Tool::Pen,
        Tool::Arrow,
        Tool::Box,
        Tool::Oval,
        Tool::Face,
        Tool::Text,
        Tool::Mosaic,
    ] {
        let mut ed = fixture();
        ed.sel = Some(r(270, 200, 500, 300));
        let before = ed.export().unwrap();
        ed.marks.push(Mark {
            tool: t,
            points: vec![p(330, 270), p(470, 306)],
            color: RED,
            weight: 3,
            text: "标注".into(),
            face: 0,
            style: Default::default(),
            filled: false,
        });
        assert!(ed.export().unwrap().bgra != before.bgra, "{t:?}");
    }
}

#[test]
fn all_native_toolbars() {
    for (tool, name) in [
        (Tool::Text, "text"),
        (Tool::Box, "shape"),
        (Tool::Mosaic, "mosaic"),
        (Tool::Face, "stickers"),
        (Tool::Arrow, "dark"),
    ] {
        let mut ed = fixture();
        ed.sel = Some(r(115, 89, 912, 395));
        ed.tool = Some(tool);
        ed.pos = p(432, 333);
        if name == "dark" {
            ed.colors = ui::Colors::new(true)
        }
        if tool == Tool::Text {
            ed.marks.push(Mark {
                tool,
                points: vec![p(688, 253)],
                color: COLORS[0],
                weight: 3,
                text: "请确认时间\n周三 09:30".into(),
                face: 0,
                style: prefs::TextStyle {
                    shadow: false,
                    underline: true,
                    ..Default::default()
                },
                filled: false,
            });
        }
        ed.render();
        let rect = ed.canvas.area();
        write(
            &format!("bar-{name}.png"),
            &ed.canvas.extract(rect).unwrap(),
        );
    }
}

#[test]
fn export_formats() {
    let mut d = sample();
    let f = d.extract(r(133, 100, 615, 345)).unwrap();
    let jpg = encode(&f, "jpg", 92).unwrap();
    assert!(jpg.starts_with(&[255, 216, 255]));
    assert!(jpg.ends_with(&[255, 217]));
    let webp = encode(&f, "WEBP", 92).unwrap();
    assert_eq!(&webp[..4], b"RIFF");
    assert_eq!(&webp[8..12], b"WEBP");
    assert!(encode(&f, "bmp", 92).is_err());
    if let Some(path) = std::env::var_os("HIGLO_CAPTURE_FIXTURES") {
        let dir = Path::new(&path);
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(dir.join("formats.jpg"), jpg).unwrap();
        std::fs::write(dir.join("formats.webp"), webp).unwrap();
        write("formats.png", &f);
    }
}

#[test]
fn landscape_design_comparison() {
    // This local demo asset is loaded only by tests. It is not linked into HigloCapture.exe.
    let mut decoder = image_webp::WebPDecoder::new(std::io::BufReader::new(
        std::fs::File::open("design/assets/wuyi.webp").unwrap(),
    ))
    .unwrap();
    let (w, h) = decoder.dimensions();
    let channels = if decoder.has_alpha() { 4 } else { 3 };
    let mut buf = vec![0u8; decoder.output_buffer_size().unwrap()];
    decoder.read_image(&mut buf).unwrap();
    let mut photo = Dib::new(w as i32, h as i32).unwrap();
    for (dst, src) in photo
        .pixels()
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .zip(buf.chunks_exact(channels))
    {
        *dst = [src[2], src[1], src[0], 255];
    }
    let screen = r(0, 0, 1440, 810);
    let desk = Dib::new(screen.w, screen.h).unwrap();
    desk.stretch(&photo, photo.area(), screen, true);
    let mut ed = editor::Editor::new(desk, screen, vec![], p(834, 325), None).unwrap();
    let crop = r(240, 86, 960, 540);
    ed.sel = Some(crop);
    ed.tool = Some(Tool::Arrow);
    ed.render();
    write("native-landscape.png", &ed.canvas.extract(screen).unwrap());
    let original = ed.base.extract(crop).unwrap();
    assert_eq!(ed.export().unwrap().bgra, original.bgra);
    ed.tool = Some(Tool::Text);
    ed.cfg.text.bg = true;
    let white = ed.layout().opts[13].mid();
    ed.press(null_mut(), white);
    ed.pos = p(915, 420);
    ed.marks.push(Mark {
        tool: Tool::Text,
        points: vec![p(325, 167)],
        color: COLORS[7],
        weight: 3,
        text: "武夷山 · 晨间竹筏".into(),
        face: 0,
        style: ed.cfg.text,
        filled: false,
    });
    ed.marks.push(Mark {
        tool: Tool::Arrow,
        points: vec![p(541, 223), p(819, 442)],
        color: COLORS[0],
        weight: 5,
        text: String::new(),
        face: 0,
        style: Default::default(),
        filled: false,
    });
    ed.render();
    write("native-annotation.png", &ed.canvas.extract(screen).unwrap());
    let final_pic = ed.export().unwrap();
    assert_ne!(final_pic.bgra, original.bgra);
    write("native-export.png", &final_pic);
}
#[test]
fn parametric_presets_and_cover() {
    let mut ed = fixture();
    ed.sel = Some(r(110, 100, 875, 412));
    ed.tool = Some(Tool::Mosaic);
    let z = ed.layout().opts[4].mid();
    ed.press(null_mut(), z);
    ed.press(null_mut(), p(180, 201));
    ed.release(p(454, 330));
    let output = ed.export().unwrap();
    for j in 101..=230 {
        for i in 70..=344 {
            let at = (j * 875 + i) * 4;
            assert_eq!(&output.bgra[at..at + 3], &[40, 40, 40]);
        }
    }
}
