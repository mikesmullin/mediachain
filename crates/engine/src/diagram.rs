use anyhow::{Result, ensure};
use base64::Engine;
use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command, Stdio},
};

// Keep text and connectors deterministic, independent of the art generator.
pub fn draw(art: &str, title: &str, out: &Path) -> Result<()> {
    let image = base64::engine::general_purpose::STANDARD.encode(fs::read(art)?);
    let title = title
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    let svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="2160" height="1320" viewBox="0 0 1800 1100">
    <defs>
      <image id="factory" width="400" height="400" xlink:href="data:image/png;base64,{image}"/>
      <style>
      text {{ font-family:DejaVu Sans;fill:#112f47 }}
      .name {{font-size:31px;font-weight:bold;text-anchor:middle}}
      .detail {{font-size:24px;fill:#435f72;text-anchor:middle}}
      .route {{fill:none;stroke:#117c80;stroke-width:5;stroke-linejoin:round}}
      .label {{font-size:21px;font-weight:bold;fill:#117c80;text-anchor:middle;letter-spacing:1px}}
      </style>
      <g id="arrow"><path fill="#117c80" d="M-19 -11L2 0L-19 11Z"/></g>
    </defs>
    <rect width="1800" height="1100" fill="#fcfdfc"/>
    <rect x="82" y="69" width="10" height="108" rx="4" fill="#148384"/>
    <text x="122" y="112" font-weight="bold" font-size="60" letter-spacing="-2">{title}</text>
    <text x="124" y="168" font-size="29" style="fill:#435f72">A software factory creates build pipelines. One of those pipelines rebuilds the factory itself.</text>
    <path d="M82 215H1718" stroke="#cddde2" stroke-width="2"/>
    <use xlink:href="#factory" x="92" y="318"/>
    <text class="name" x="292" y="753">Software factory</text>
    <text class="detail" x="292" y="795">Defines and deploys pipelines</text>
    <path class="route" d="M490 530 H648 M648 530 V402 Q648 382 668 382 H815 M648 530 V717 Q648 737 668 737 H815"/>
    <circle cx="648" cy="530" r="7.5" fill="#117c80"/>
    <use xlink:href="#arrow" x="816" y="382"/><use xlink:href="#arrow" x="816" y="737"/>
    <text class="label" x="567" y="506">CREATES</text>
    <use xlink:href="#factory" transform="translate(835 254) scale(.6)"/>
    <text class="name" x="955" y="528">Service factory</text>
    <text class="detail" x="955" y="568">Builds the application</text>
    <use xlink:href="#factory" transform="translate(835 610) scale(.6)"/>
    <text class="name" x="955" y="883">Tooling factory</text>
    <text class="detail" x="955" y="923">Builds the parent’s source</text>
    <path class="route" d="M1096 382H1374 M1096 737H1374"/>
    <use xlink:href="#arrow" x="1375" y="382"/><use xlink:href="#arrow" x="1375" y="737"/>
    <text class="label" x="1235" y="356">RELEASES</text>
    <text class="label" x="1235" y="711">TESTS</text>
    <g transform="translate(1424 295)">
      <rect x="10" y="12" width="216" height="154" rx="14" fill="#c4dcdf"/>
      <rect width="216" height="154" rx="13" fill="white" stroke="#14364e" stroke-width="6"/>
      <path fill="#14364e" d="M0 36V12Q0 0 12 0H204Q216 0 216 12V36Z"/>
      <circle cx="20" cy="17" r="5" fill="#ef7646"/><circle cx="37" cy="17" r="5" fill="#f6bf54"/><circle cx="54" cy="17" r="5" fill="#59ceb6"/>
      <rect x="20" y="57" width="57" height="76" rx="6" fill="#cceee8"/>
      <path fill="none" stroke="#198985" stroke-width="10" stroke-linecap="round" d="M100 65H188 M100 93H157 M100 121H175"/>
    </g>
    <text class="name" x="1532" y="528">Application</text>
    <text class="detail" x="1532" y="568">Runs for end users</text>
    <g transform="translate(1455 642)" stroke-width="6" stroke-linejoin="round">
      <path fill="#fce6cf" d="M11 12H129L166 49V195H11Z"/>
      <path fill="white" stroke="#14364e" d="M0 0H117L154 37V183H0Z"/>
      <path fill="#dceced" stroke="#14364e" d="M117 0V37H154Z"/>
      <path d="M22 58H44 M58 58H119" stroke="#d76130"/>
      <path d="M22 95H44 M33 84V106 M58 95H129 M22 132H44 M33 121V143 M58 132H92" stroke="#168278"/>
      <circle cx="147" cy="158" r="39" fill="#168278" stroke="white"/>
      <path d="M128 158L141 171L167 143" fill="none" stroke="white" stroke-linecap="round" stroke-width="8"/>
    </g>
    <text class="name" x="1532" y="883">Factory update</text>
    <text class="detail" x="1532" y="923">Verified build of the parent</text>
    <path d="M1532 947V985Q1532 1012 1505 1012H319Q292 1012 292 985V850" fill="none" stroke="#ca5026" stroke-width="6"/>
    <path d="M278 857L292 832L306 857Z" fill="#ca5026"/>
    <rect x="542" y="983" width="740" height="58" rx="29" fill="#fff0e6"/>
    <text class="name" style="fill:#a43d19;font-size:26px" x="912" y="1021">Deploy the tested update to the original factory</text>
    </svg>"##
    );
    let mut p = Command::new("rsvg-convert")
        .arg("-o")
        .arg(out)
        .stdin(Stdio::piped())
        .spawn()?;
    p.stdin.take().unwrap().write_all(svg.as_bytes())?;
    ensure!(p.wait()?.success(), "SVG rendering failed");
    Ok(())
}
