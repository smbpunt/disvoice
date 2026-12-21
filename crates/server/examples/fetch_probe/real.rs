//! Measure (d), real part: 20 public pages and 3 YouTube videos, each
//! loaded once (plus its thumbnail, once), through the whole checks.

use std::time::{Duration, Instant};

use crate::net::{
    Client, Connect, Fetched, LOAD_TIME, PAGE_LIMIT, Resolve, SystemResolver, TcpConnector,
    webpki_tls,
};
use crate::{page, picture};

pub const PAGES: [&str; 20] = [
    "https://fr.wikipedia.org/wiki/Rust_(langage)",
    "https://en.wikipedia.org/wiki/Voice_over_IP",
    "https://github.com/rust-lang/rust",
    "https://doc.rust-lang.org/book/",
    "https://www.lemonde.fr/",
    "https://www.bbc.com/news",
    "https://www.theguardian.com/international",
    "https://developer.mozilla.org/en-US/docs/Web/HTML",
    "https://docs.python.org/3/",
    "https://blog.rust-lang.org/",
    "https://news.ycombinator.com/",
    "https://www.lefigaro.fr/",
    "https://stackoverflow.com/questions",
    "https://www.nytimes.com/",
    "https://arstechnica.com/",
    "https://www.legifrance.gouv.fr/",
    "https://www.debian.org/",
    "https://www.aozora.gr.jp/",
    "http://lib.ru/",
    "https://www.service-public.fr/",
];

pub const VIDEOS: [&str; 3] = [
    "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
    "https://youtu.be/jNQXAC9IVRw",
    "https://www.youtube.com/watch?v=9bZkp7q19f0",
];

const OEMBED: &str = "https://www.youtube.com/oembed";
const IMAGE_LIMIT: usize = 25 * 1024 * 1024;

#[derive(Debug, Default)]
pub struct Outcome {
    pub link: String,
    pub title: Option<String>,
    pub site: Option<String>,
    pub description: bool,
    pub charset: String,
    pub redirects: u32,
    pub truncated: bool,
    pub page_bytes: usize,
    pub error: Option<String>,
    pub page_ms: f64,
    pub image_host: Option<String>,
    pub image: Option<String>,
    pub total_ms: f64,
}

fn youtube(link: &str) -> bool {
    url::Url::parse(link)
        .ok()
        .and_then(|u| u.host_str().map(str::to_owned))
        .is_some_and(|h| {
            matches!(
                h.as_str(),
                "youtube.com" | "www.youtube.com" | "m.youtube.com" | "youtu.be"
            )
        })
}

async fn thumb<R: Resolve, C: Connect>(client: &Client<R, C>, link: &str, out: &mut Outcome) {
    out.image_host = url::Url::parse(link)
        .ok()
        .and_then(|u| u.host_str().map(str::to_owned));
    let r = client.load(link, IMAGE_LIMIT, LOAD_TIME).await;
    out.image = Some(match r {
        Err(e) => format!("load failed: {e:?}"),
        Ok(f) if f.truncated => "image too large".into(),
        Ok(f) => {
            let n = f.body.len();
            let r =
                tokio::task::spawn_blocking(move || picture::thumbnail(&f.body, 512 * 1024 * 1024))
                    .await;
            match r {
                Ok(Ok(o)) => format!(
                    "{n} B -> {}x{} {} {} B",
                    o.width,
                    o.height,
                    if o.png { "PNG" } else { "JPEG" },
                    o.bytes.len()
                ),
                Ok(Err(e)) => format!("{n} B, refused {e:?}"),
                Err(_) => "panic".into(),
            }
        }
    });
}

pub async fn preview<R: Resolve, C: Connect>(
    client: &Client<R, C>,
    link: &str,
    oembed: &str,
) -> Outcome {
    let t = Instant::now();
    let mut out = Outcome {
        link: link.to_owned(),
        ..Default::default()
    };
    if youtube(link) {
        let q = url::Url::parse_with_params(oembed, &[("url", link), ("format", "json")]).unwrap();
        let r = client.load(q.as_str(), 64 * 1024, LOAD_TIME).await;
        out.page_ms = t.elapsed().as_secs_f64() * 1000.0;
        match r {
            Err(e) => out.error = Some(format!("{e:?}")),
            Ok(f) => {
                out.page_bytes = f.body.len();
                let v: serde_json::Value = serde_json::from_slice(&f.body).unwrap_or_default();
                let s = |k: &str| v.get(k).and_then(|x| x.as_str()).map(str::to_owned);
                out.title = s("title").map(|t| page::clean(&t, 150));
                out.site = s("author_name").map(|t| page::clean(&t, 64));
                out.charset = "json".into();
                if let Some(th) = s("thumbnail_url") {
                    let allowed = url::Url::parse(&th).ok().is_some_and(|u| {
                        u.scheme() == "https"
                            && u.host_str()
                                .is_some_and(|h| h == "ytimg.com" || h.ends_with(".ytimg.com"))
                    });
                    if allowed {
                        thumb(client, &th, &mut out).await;
                    } else {
                        out.image = Some(format!("thumbnail refused: {th}"));
                    }
                }
            }
        }
    } else {
        let r = client.load(link, PAGE_LIMIT, LOAD_TIME).await;
        out.page_ms = t.elapsed().as_secs_f64() * 1000.0;
        match r {
            Err(e) => out.error = Some(format!("{e:?}")),
            Ok(Fetched {
                truncated,
                final_url,
                content_type,
                body,
                redirects,
            }) => {
                out.redirects = redirects;
                out.truncated = truncated;
                out.page_bytes = body.len();
                if picture::sniff(&body).is_some() {
                    out.title = Some("(direct image)".into());
                } else {
                    let p = page::parse(&body, content_type.as_deref());
                    out.title = p.title;
                    out.site = p.site_name;
                    out.description = p.description.is_some();
                    out.charset = p.charset.into();
                    if out.title.is_some() {
                        if let Some(img) = p.image.and_then(|i| final_url.join(&i).ok()) {
                            thumb(client, img.as_str(), &mut out).await;
                        }
                    }
                }
            }
        }
    }
    out.total_ms = t.elapsed().as_secs_f64() * 1000.0;
    out
}

fn p95(mut v: Vec<f64>) -> f64 {
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let i = ((v.len() as f64) * 0.95).ceil() as usize;
    v[i.saturating_sub(1).min(v.len() - 1)]
}

fn report(outs: &[Outcome]) {
    for o in outs {
        println!(
            "  {} | title {:?} | site {:?} | desc {} | {} | redirects {} | truncated {} | {} B | page {:.0} ms | image host {:?}: {:?} | total {:.0} ms | err {:?}",
            o.link,
            o.title,
            o.site,
            o.description,
            o.charset,
            o.redirects,
            o.truncated,
            o.page_bytes,
            o.page_ms,
            o.image_host,
            o.image,
            o.total_ms,
            o.error
        );
    }
    let pages = outs.iter().filter(|o| !youtube(&o.link));
    let titled = pages.clone().filter(|o| o.title.is_some()).count();
    let strict = pages
        .clone()
        .filter(|o| o.title.is_some() && !o.truncated)
        .count();
    println!("  pages with a title, strict F409 (page over 1 MB = no preview): {strict}");
    let vids = outs
        .iter()
        .filter(|o| youtube(&o.link) && o.title.is_some())
        .count();
    println!(
        "  titles: pages {titled}/{}, videos {vids}/{}",
        pages.count(),
        outs.iter().filter(|o| youtube(&o.link)).count()
    );
    println!(
        "  p95 page only {:.0} ms, p95 full preview {:.0} ms (over all 23)",
        p95(outs.iter().map(|o| o.page_ms).collect()),
        p95(outs.iter().map(|o| o.total_ms).collect())
    );
    let ok: Vec<&Outcome> = outs.iter().filter(|o| o.title.is_some()).collect();
    if !ok.is_empty() {
        println!(
            "  p95 over previews obtained ({}): page {:.0} ms, full {:.0} ms",
            ok.len(),
            p95(ok.iter().map(|o| o.page_ms).collect()),
            p95(ok.iter().map(|o| o.total_ms).collect())
        );
    }
}

pub async fn run() {
    let marker = "/private/tmp/claude-501/s/949203102230/scratchpad/d-real.done";
    if std::path::Path::new(marker).exists() {
        println!("(d) real already run once: refusing to load again.");
        return;
    }
    std::fs::write(marker, "started").unwrap();
    println!("== (d) real pages (system resolver, TCP, webpki roots), one at a time");
    let client = Client {
        resolve: SystemResolver,
        connect: TcpConnector,
        tls: webpki_tls(),
        own: vec![],
        keep_truncated: true,
    };
    let mut outs = vec![];
    for link in PAGES.iter().chain(VIDEOS.iter()) {
        outs.push(preview(&client, link, OEMBED).await);
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    report(&outs);
}

/// Same pipeline against the fake site, to check it before the real run.
pub async fn fake_rehearsal() {
    use crate::fake::{self, FakeConnector, FakeResolver};
    println!("== (d) rehearsal on fake sites");
    let site = fake::start();
    let mut img = image::RgbImage::new(1200, 630);
    for (x, y, p) in img.enumerate_pixels_mut() {
        *p = image::Rgb([x as u8, y as u8, 90]);
    }
    let mut jpg = std::io::Cursor::new(Vec::new());
    img.write_to(&mut jpg, image::ImageFormat::Jpeg).unwrap();
    {
        let mut p = site.pages.lock().unwrap();
        p.insert("img.jpg".into(), ("image/jpeg".into(), jpg.into_inner()));
        let latin: Vec<u8> = "<html><head><meta http-equiv=\"Content-Type\" content=\"text/html; charset=iso-8859-1\"><title>Caf\u{e9} &amp; th\u{e9}</title><meta property=\"og:image\" content=\"/page/img.jpg\"><meta name=description content='d\u{e9}j\u{e0}'></head><body>"
            .chars()
            .map(|c| c as u32 as u8)
            .collect();
        p.insert("latin".into(), ("text/html".into(), latin));
        p.insert(
            "oembed".into(),
            (
                "application/json".into(),
                br#"{"title":"A video","author_name":"Chan","thumbnail_url":"https://i.ytimg.com/vi/x/hqdefault.jpg"}"#.to_vec(),
            ),
        );
    }
    let mut r = FakeResolver::default();
    r.names.insert(
        "tls.probe-site.com".into(),
        vec!["93.184.215.20".parse().unwrap()],
    );
    r.names
        .insert("i.ytimg.com".into(), vec!["93.184.215.20".parse().unwrap()]);
    let mut connect = FakeConnector::new(&site);
    connect.tls_ips = vec!["93.184.215.20".parse().unwrap()];
    let client = Client {
        resolve: r,
        connect,
        tls: crate::net::tls_with(site.roots.clone()),
        own: vec![],
        keep_truncated: false,
    };
    let outs = vec![
        preview(&client, "https://tls.probe-site.com/page/latin", OEMBED).await,
        preview(&client, "https://tls.probe-site.com/page/img.jpg", OEMBED).await,
        preview(
            &client,
            "https://www.youtube.com/watch?v=x",
            "https://tls.probe-site.com/page/oembed",
        )
        .await,
    ];
    report(&outs);
}
