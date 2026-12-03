use crate::hammer::StageSummary;
use chrono::Local;
use printpdf::*;
use std::fs::File;
use std::io::BufWriter;
use std::path::Path;

pub fn generate_pdf_report(
    target: &str,
    stages: &[StageSummary],
    out_path: &Path,
) -> Result<(), String> {
    let (doc, page1, layer1) = PdfDocument::new(
        "Nexus Fleet Chaos & Load Test Report",
        Mm(210.0),
        Mm(297.0),
        "Layer 1",
    );

    let font_regular = doc
        .add_builtin_font(BuiltinFont::Helvetica)
        .map_err(|e| format!("Font error: {}", e))?;
    let font_bold = doc
        .add_builtin_font(BuiltinFont::HelveticaBold)
        .map_err(|e| format!("Font error: {}", e))?;
    let font_mono = doc
        .add_builtin_font(BuiltinFont::Courier)
        .map_err(|e| format!("Font error: {}", e))?;

    let mut cur_page = page1;
    let mut cur_layer = layer1;
    let mut y = 280.0_f32;

    // Header
    doc.get_page(cur_page).get_layer(cur_layer).use_text(
        "NEXUS FLEET - CHAOS & LOAD TEST REPORT",
        16.0,
        Mm(15.0),
        Mm(y),
        &font_bold,
    );
    y -= 7.0;
    let ts = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    doc.get_page(cur_page).get_layer(cur_layer).use_text(
        format!("Target: {}   |   Generated: {}", target, ts),
        10.0,
        Mm(15.0),
        Mm(y),
        &font_regular,
    );
    y -= 6.0;

    let tripped = stages.iter().any(|s| s.circuit_breaker_tripped);
    let verdict = if stages.is_empty() {
        "VERDICT: NO COMPLETED STAGES"
    } else if tripped {
        "VERDICT: BREAKING POINT REACHED (CIRCUIT BREAKER TRIPPED)"
    } else {
        "VERDICT: ALL STAGES COMPLETED WITHOUT CIRCUIT BREAKER"
    };
    doc.get_page(cur_page)
        .get_layer(cur_layer)
        .use_text(verdict, 11.0, Mm(15.0), Mm(y), &font_bold);
    y -= 10.0;

    for st in stages {
        if y < 65.0 {
            let (p, l) = doc.add_page(Mm(210.0), Mm(297.0), "Layer 1");
            cur_page = p;
            cur_layer = l;
            y = 280.0;
        }

        let badge = if st.circuit_breaker_tripped {
            "[FAILED / CIRCUIT BREAKER]"
        } else {
            "[COMPLETED]"
        };
        doc.get_page(cur_page).get_layer(cur_layer).use_text(
            format!("Stage: {} ({:.1}s) {}", st.stage_name.to_uppercase(), st.duration_secs, badge),
            12.0,
            Mm(15.0),
            Mm(y),
            &font_bold,
        );
        y -= 6.0;

        let line1 = format!(
            "HTTP: total={} ({:.1} req/s) | 2xx/3xx={} | 4xx={} | 5xx={} | net/timeout={}",
            st.total_http, st.rps, st.ok_2xx, st.err_4xx, st.err_5xx, st.err_net
        );
        doc.get_page(cur_page)
            .get_layer(cur_layer)
            .use_text(line1, 9.0, Mm(18.0), Mm(y), &font_mono);
        y -= 5.0;

        let line2 = format!(
            "Latency (ms): p50={} | p95={} | p99={} | max={}",
            st.p50_ms, st.p95_ms, st.p99_ms, st.max_ms
        );
        doc.get_page(cur_page)
            .get_layer(cur_layer)
            .use_text(line2, 9.0, Mm(18.0), Mm(y), &font_mono);
        y -= 5.0;

        let line3 = format!(
            "WebSocket: attempts={} | connected={} | failed={} | frames_sent={} | dropped={}",
            st.ws_attempts, st.ws_connected, st.ws_failed, st.ws_frames_sent, st.ws_dropped
        );
        doc.get_page(cur_page)
            .get_layer(cur_layer)
            .use_text(line3, 9.0, Mm(18.0), Mm(y), &font_mono);
        y -= 5.0;

        let statuses: Vec<String> = st
            .status_counts
            .iter()
            .map(|(k, v)| format!("{}: {}", k, v))
            .collect();
        if !statuses.is_empty() {
            doc.get_page(cur_page).get_layer(cur_layer).use_text(
                format!("Statuses: {}", statuses.join(", ")),
                8.5,
                Mm(18.0),
                Mm(y),
                &font_regular,
            );
            y -= 5.0;
        }

        if !st.sample_errors.is_empty() {
            doc.get_page(cur_page).get_layer(cur_layer).use_text(
                "Sample Errors:",
                9.0,
                Mm(18.0),
                Mm(y),
                &font_bold,
            );
            y -= 4.5;
            for err in st.sample_errors.iter().take(6) {
                if y < 20.0 {
                    let (p, l) = doc.add_page(Mm(210.0), Mm(297.0), "Layer 1");
                    cur_page = p;
                    cur_layer = l;
                    y = 280.0;
                }
                let clean: String = err
                    .chars()
                    .filter(|c| c.is_ascii() && !c.is_control())
                    .take(92)
                    .collect();
                doc.get_page(cur_page).get_layer(cur_layer).use_text(
                    format!("- {}", clean),
                    8.0,
                    Mm(20.0),
                    Mm(y),
                    &font_mono,
                );
                y -= 4.2;
            }
        }

        y -= 5.0;
    }

    let file = File::create(out_path).map_err(|e| format!("Create PDF failed: {}", e))?;
    doc.save(&mut BufWriter::new(file))
        .map_err(|e| format!("Save PDF failed: {}", e))?;
    Ok(())
}
