//! 관계형: 2단 본문 맨 위 문단 기준(`VertRelTo::Para`)·위아래 배치(`TopAndBottom`)
//! 전폭 머리 표의 정위치와 두 단 본문 비겹침.
//!
//! 다단 쪽에서 `VertRelTo::Para` 전폭 개체는 소유 단(첫 단)이 본문 흐름 안에서 직접
//! 배치한다. 소유 단의 `y_offset` 을 `body_wide_reserved` 로 미리 밀면 문단 기준 표가
//! 자기 높이만큼 아래로 밀려 첫 단 뒤 문단과 둘째 단 본문을 덮어 겹친다.
//! 또한 `VertRelTo::Para` 표의 본문 폭 예약 높이에도 바깥 위·아래 여백을 반영해야
//! 둘째 단 첫 줄이 표 바깥 상자 아래에서 시작한다.
//! 표본은 한글 2024(13.0.0.711)가 저장한 공개용 익명 2단 HWPX 다.
#![cfg(not(target_arch = "wasm32"))]

use rhwp::model::control::Control;
use rhwp::renderer::render_tree::{RenderNode, RenderNodeType};
use rhwp::wasm_api::HwpDocument;

const SAMPLE: &str = "samples/body-wide-para-float-two-columns.hwpx";
const EIGHT_MM_COLUMN_GAP: i16 = 2268;

fn hu_to_px(hu: i16) -> f64 {
    f64::from(hu) * 96.0 / 7200.0
}

struct PageGeometry {
    body_top: f64,
    table_top: Option<f64>,
    table_bottom: Option<f64>,
    column_text_tops: Vec<f64>,
}

fn page_geometry(doc: &HwpDocument, page: u32) -> PageGeometry {
    fn has_visible_text(node: &RenderNode) -> bool {
        matches!(&node.node_type, RenderNodeType::TextRun(run) if !run.text.trim().is_empty())
            || node.children.iter().any(has_visible_text)
    }
    fn first_text_line_top(node: &RenderNode) -> Option<f64> {
        if matches!(node.node_type, RenderNodeType::TextLine(_)) {
            return has_visible_text(node).then_some(node.bbox.y);
        }
        if matches!(node.node_type, RenderNodeType::Table(_)) {
            return None;
        }
        node.children.iter().find_map(first_text_line_top)
    }
    fn walk(node: &RenderNode, out: &mut PageGeometry) {
        match &node.node_type {
            RenderNodeType::Body { .. } => {
                out.body_top = node.bbox.y;
            }
            RenderNodeType::Column(_) => {
                if let Some(top) = node.children.iter().find_map(first_text_line_top) {
                    out.column_text_tops.push(top);
                }
            }
            RenderNodeType::Table(_) => {
                out.table_top = Some(node.bbox.y);
                out.table_bottom = Some(node.bbox.y + node.bbox.height);
                return;
            }
            _ => {}
        }
        for child in &node.children {
            walk(child, out);
        }
    }
    let mut out = PageGeometry {
        body_top: 0.0,
        table_top: None,
        table_bottom: None,
        column_text_tops: Vec::new(),
    };
    walk(&doc.build_page_render_tree(page).unwrap().root, &mut out);
    out
}

fn assert_para_head_table_clears_both_columns(
    doc: &HwpDocument,
    outer_top: i16,
    outer_bottom: i16,
) {
    assert_eq!(doc.page_count(), 1, "독립 한글 2024 출력과 같은 1쪽");
    let g = page_geometry(doc, 0);
    let table_top = g
        .table_top
        .expect("전폭 문단 기준 머리 표가 1쪽에 그려져야 한다");
    let table_bottom = g
        .table_bottom
        .expect("전폭 문단 기준 머리 표가 1쪽에 그려져야 한다");
    let expected_top = g.body_top + hu_to_px(outer_top);
    let reserved_bottom = table_bottom + hu_to_px(outer_bottom);

    assert!(
        (table_top - expected_top).abs() <= 0.5,
        "머리 표 위끝({table_top:.1})이 본문 상단+위 여백({expected_top:.1})에서 벗어나 아래로 밀렸다"
    );
    assert_eq!(
        g.column_text_tops.len(),
        2,
        "두 단 모두 본문 글줄을 담아야 한다"
    );
    for (col_idx, text_top) in g.column_text_tops.iter().enumerate() {
        assert!(
            *text_top >= reserved_bottom - 0.5,
            "{col_idx}단 첫 줄({text_top:.1})이 머리 표 바깥 상자 바닥({reserved_bottom:.1})과 겹친다"
        );
        assert!(
            (*text_top - reserved_bottom).abs() <= 0.5,
            "{col_idx}단 첫 줄({text_top:.1})이 머리 표 바깥 상자 바닥({reserved_bottom:.1})과 일치해야 한다"
        );
    }
}

#[test]
fn hancom_saved_para_head_table_does_not_push_owner_column_down() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(SAMPLE);
    let mut doc = HwpDocument::from_bytes(&std::fs::read(path).unwrap()).unwrap();
    doc.set_hangul2024_compat(true);

    let (outer_top, outer_bottom) = doc.document().sections[0].paragraphs[0]
        .controls
        .iter()
        .find_map(|c| match c {
            Control::Table(t) if !t.common.treat_as_char => {
                Some((t.outer_margin_top, t.outer_margin_bottom))
            }
            _ => None,
        })
        .expect("0번 문단의 전폭 문단 기준 표");

    assert_para_head_table_clears_both_columns(&doc, outer_top, outer_bottom);
}

#[test]
fn created_para_head_table_clears_both_columns_with_outer_margins() {
    let mut doc = HwpDocument::create_empty();
    doc.create_blank_document().unwrap();
    let made = doc.create_table_native(0, 0, 0, 3, 6).unwrap();
    let made_val: serde_json::Value = serde_json::from_str(&made).unwrap();
    let para = made_val["paraIdx"].as_u64().unwrap() as usize;
    let control = made_val["controlIdx"].as_u64().unwrap() as usize;
    doc.set_table_properties_native(
        0,
        para,
        control,
        r#"{"treatAsChar":false,"textWrap":"TopAndBottom","vertRelTo":"Para","horzRelTo":"Page","vertAlign":"Top","horzAlign":"Left","vertOffset":0,"horzOffset":0}"#,
    )
    .unwrap();
    let props: serde_json::Value = serde_json::from_str(
        &doc.get_table_properties(0, para as u32, control as u32)
            .unwrap(),
    )
    .unwrap();
    let outer_top = props["outerTop"].as_i64().unwrap() as i16;
    let outer_bottom = props["outerBottom"].as_i64().unwrap() as i16;

    for i in 0..45 {
        let p = para + 1 + i;
        if i > 0 {
            doc.insert_paragraph_native(0, p).unwrap();
        }
        doc.insert_text(
            0,
            p as u32,
            0,
            &format!("문항 {:02} 예시 본문 한 줄", i + 1),
        )
        .unwrap();
    }
    doc.set_column_def_native(0, 2, 0, true, EIGHT_MM_COLUMN_GAP)
        .unwrap();

    assert_para_head_table_clears_both_columns(&doc, outer_top, outer_bottom);
}
