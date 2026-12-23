//! CSS editor flow untuk renderer web. Disimpan di modul tanpa fitur `web` supaya tes bisa
//! memeriksa aturan responsif (UX-UI-008) tanpa mengompilasi Dioxus.

pub const EXTRA_STYLE: &str = r#"
/* Baseline tombol dan input yang dulu datang dari preflight Tailwind (sudah dimatikan). Ditaruh di
   layer legacy yang paling rendah, sehingga utilitas bg-* tetap menang dan kelas lama tetap menang
   atas selektor elemen ini. */
button,input,select,optgroup,textarea{background-color:transparent;opacity:1}
.nav-tabs{display:flex;gap:8px}.nav-tab{height:34px;padding:0 14px;border-radius:7px;background:var(--surface-2);font-size:13px}.nav-tab:hover{background:var(--surface-3)}
.list-page .list-body{padding:24px 26px}.flow-list{list-style:none;margin:0;padding:0;display:grid;gap:10px;max-width:520px}.flow-list .palette-item{height:auto;padding:12px 14px;flex-direction:column;align-items:flex-start;gap:4px}
.canvas-section h2{margin:0;padding:14px 26px 0;font-size:12px;letter-spacing:.06em;text-transform:uppercase;color:var(--text-muted);font-weight:600}
.flow-edges{padding:14px 26px 18px;border-top:1px solid var(--line)}.flow-edges h2{margin:0;font-size:12px;letter-spacing:.06em;text-transform:uppercase;color:var(--text-muted);font-weight:600}
.edge-list{margin:10px 0 0;padding-left:18px;font-size:12px;color:var(--text-soft);line-height:1.7}
.button-danger{background:#4A2A2F;color:#F6C9CE;margin-top:8px}
.codegen-panel{padding:14px 26px 18px;border-top:1px solid var(--line)}.codegen-panel h2{margin:0;font-size:12px;letter-spacing:.06em;text-transform:uppercase;color:var(--text-muted);font-weight:600}
.codegen-summary{margin:10px 0 0;font-size:12px;color:var(--text-soft)}.codegen-losses{margin:8px 0 0;padding-left:18px;font-size:12px;color:#F7C879;line-height:1.6}
.codegen-source{margin:10px 0 0;max-height:360px;overflow:auto;padding:12px 14px;border-radius:8px;background:#0F1A28;color:var(--text-soft);font:12px/1.5 Consolas,monospace;white-space:pre}
.canvas-viewport{user-select:none}.module-card{cursor:grab}
.module-card:focus-visible,.codegen-source:focus-visible,.codegen-losses:focus-visible{outline:2px solid #9CC4FF;outline-offset:2px}
.field-input{width:100%;height:42px;padding:0 15px;border-radius:6px;background:#233247;color:var(--text);border:1px solid var(--line);font:inherit;font-size:13px}
.validation-card h2{margin:0 0 8px;font-size:10px;letter-spacing:.06em;text-transform:uppercase;color:#A9E2D2;font-weight:600}
.module-card.flagged{outline:2px solid #F26D6D;outline-offset:2px}
.connect-form{display:grid;gap:8px;margin:18px 0}
"#;

pub const STYLE: &str = r#"
:root { color-scheme:dark; font-family:Inter,ui-sans-serif,system-ui,-apple-system,"Segoe UI",sans-serif; background:var(--bg); color:var(--text) } *{box-sizing:border-box} body{margin:0;background:var(--bg)} button{font:inherit;color:inherit;border:0;cursor:pointer}.app-shell{min-height:100vh;background:var(--bg)}.topbar{height:72px;display:flex;align-items:center;gap:22px;padding:0 22px;background:#11192A;border-bottom:1px solid var(--line-strong)}.brand-lockup{display:flex;align-items:center;gap:12px;font-size:22px;min-width:126px}.brand-mark{width:8px;height:29px;border-radius:4px;background:var(--accent);display:inline-block}.topbar-divider{width:1px;height:38px;background:var(--line-strong)}.breadcrumb{font-size:15px}.version{margin-left:8px;color:#8DA2B7;font-size:11px}.top-actions{margin-left:auto;display:flex;gap:12px;align-items:center}.button,.concept-badge{height:38px;padding:0 20px;border-radius:7px;font-size:13px}.button-validate{background:#27483D;color:#C9F3E0}.button-save{background:#263F60;color:var(--text-strong)}.concept-badge{display:flex;align-items:center;background:#343248;color:#DCCCF7;font-size:11px;letter-spacing:.06em}.workspace{display:grid;grid-template-columns:226px minmax(600px,1fr) 307px;min-height:100vh}.palette,.inspector{background:var(--surface);padding:30px 20px}.palette{border-right:1px solid #2E3D4F}.inspector{border-left:1px solid #2E3D4F;padding:28px 24px}.eyebrow{color:#7D92A7;font-size:10px;letter-spacing:.08em;margin-bottom:16px}.palette-item{width:100%;height:51px;display:flex;align-items:center;gap:11px;padding:0 14px;margin-bottom:13px;border-radius:8px;background:var(--surface-2);text-align:left;font-size:14px}.palette-item:hover{background:var(--surface-3)}.palette-dot,.selected-dot{width:10px;height:10px;border-radius:3px;display:inline-block;flex:none}.palette-separator,.inspector-divider{height:1px;background:var(--surface-3);margin:22px 0}.library-name{font-size:13px;margin-top:28px}.library-path,.palette-note{color:#8DA3B9;font-size:11px}.palette-note{margin-top:45px;line-height:1.45}.canvas-panel{background:#202A37;min-width:0}.canvas-header{height:92px;display:flex;justify-content:space-between;align-items:center;padding:18px 26px;border-bottom:1px solid var(--line)}h1{margin:0;font-size:20px;font-weight:600}.canvas-header p{color:var(--text-muted);font-size:12px;margin:8px 0 0}.zoom-controls{display:flex;align-items:center;gap:12px;padding:7px 12px;border-radius:7px;background:#334456;font-size:12px}.zoom-controls button{width:22px;height:22px;border-radius:4px;background:#415367}.canvas-viewport{overflow:auto;height:calc(100vh - 70px);min-height:560px;padding:24px}.canvas-stage{position:relative;width:760px;height:620px;background-image:radial-gradient(#526273 1px,transparent 1px);background-size:22px 22px}.edge-layer{position:absolute;inset:0;overflow:visible;pointer-events:none}.module-card{position:absolute;z-index:1;width:176px;height:88px;padding:15px 14px;display:flex;flex-direction:column;align-items:flex-start;gap:7px;border-radius:9px;border-top:4px solid var(--blue);background:#273646;text-align:left;box-shadow:0 4px 10px #0b111b55}.module-card:hover,.module-card.selected{outline:2px solid var(--accent);outline-offset:2px}.module-kind{font-size:10px;letter-spacing:.04em;text-transform:uppercase}.module-card strong{font-size:15px;font-weight:600}.module-card small{color:#A9B9CB;font-size:10px;max-width:148px;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}.status-line{height:50px;padding:16px 26px;color:#8DA3B9;font-size:11px;border-top:1px solid var(--line)}.inspector h2{margin:0;font-size:19px;font-weight:600}.selected-module{display:flex;align-items:center;gap:10px;min-height:61px;padding:0 15px;margin:14px 0 25px;border-radius:8px;background:#333B44;font-size:14px}.field{margin:0 0 18px}.field-label{display:block;color:#9FB1C3;font-size:12px;margin-bottom:8px}.field-value{padding:11px 15px;border-radius:6px;background:#233247;font-size:13px;min-height:42px}.validation-card{margin-top:30px;padding:16px 15px;border-radius:8px;background:#203B39;color:#CBE9DC;font-size:12px;line-height:1.45}.validation-card p{margin:3px 0}.validation-title{color:#A9E2D2;font-size:10px;letter-spacing:.06em;margin-bottom:8px}.empty-inspector{color:#9FB1C3;font-size:13px;line-height:1.5}.inspector-foot{display:block;color:#7F92A5;font-size:10px;margin-top:110px}.error-page{padding:48px}@media(max-width:1100px){.workspace{grid-template-columns:200px minmax(560px,1fr) 260px}.palette{padding-left:14px;padding-right:14px}.inspector{padding-left:18px;padding-right:18px}}@media(max-width:1000px){.workspace{grid-template-columns:1fr}.palette{border-right:0;border-bottom:1px solid #2E3D4F}.inspector{border-left:0;border-top:1px solid #2E3D4F}.canvas-header{height:auto;flex-wrap:wrap;align-items:flex-start;gap:12px;padding:18px 16px}.top-actions{flex-wrap:wrap;margin-left:0}.canvas-viewport{height:auto;min-height:0;padding:16px}}
"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gap_ux_ui_008_editor_tidak_memaksa_lebar_minimum_980_px() {
        assert!(
            !STYLE.contains("min-width:980px"),
            "body tidak boleh memaksa 980 px"
        );
    }

    #[test]
    fn gap_ux_ui_008_satu_kolom_di_lebar_sempit() {
        let lebar = STYLE
            .find("@media(max-width:1100px)")
            .expect("aturan 1100 px ada");
        let sempit = STYLE
            .find("@media(max-width:1000px)")
            .expect("aturan sempit ada");
        assert!(sempit > lebar, "aturan sempit harus menimpa aturan 1100 px");
        let aturan = &STYLE[sempit..];
        assert!(
            aturan.contains(".workspace{grid-template-columns:1fr}"),
            "{aturan}"
        );
        assert!(aturan.contains(".canvas-header{height:auto"), "{aturan}");
        assert!(aturan.contains(".top-actions{flex-wrap:wrap"), "{aturan}");
    }
}
