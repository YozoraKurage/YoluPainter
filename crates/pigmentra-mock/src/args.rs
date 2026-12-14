//! 引数の読み取り。

use std::path::PathBuf;

use pigmentra_app::app::Tab;
use pigmentra_app::lang::Lang;

use crate::scene::Scene;
use crate::sketches;

pub const USAGE: &str = "usage: mock --list | --panel <name> | --sketch <name> | --gallery \
[--png <out.png>] [--lang ja|en|zh-TW] [--size <width>x<height>] [--scale <factor>] [--scene empty|layers]";

/// 大きさ（論理の点）の上限と、拡大率の上限。
pub const MAX_POINTS: f32 = 8192.0;
pub const MAX_SCALE: f32 = 8.0;

/// 何を出すか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    /// 本物のパネル（ドックのタブ）。
    Panel(Tab),
    /// 登録した下書き（`sketches::SKETCHES` の名前）。
    Sketch(&'static str),
    /// 部品の見本帳。
    Gallery,
}

impl Target {
    /// 大きさを決めなかったときの大きさ（論理の点）。
    fn default_size(self) -> [f32; 2] {
        match self {
            Target::Panel(_) | Target::Sketch(_) => [360.0, 720.0],
            Target::Gallery => [640.0, 900.0],
        }
    }

    /// ウィンドウの題に出す名前。
    pub fn label(self) -> String {
        match self {
            Target::Panel(tab) => tab.key().to_owned(),
            Target::Sketch(name) => format!("sketch {name}"),
            Target::Gallery => "gallery".to_owned(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Options {
    pub target: Target,
    pub png: Option<PathBuf>,
    pub lang: Lang,
    pub size: [f32; 2],
    pub scale: f32,
    pub scene: Scene,
}

#[derive(Debug, PartialEq)]
pub enum Command {
    List,
    Show(Options),
}

pub fn parse(args: &[String]) -> Result<Command, String> {
    let mut list = false;
    let mut target = None;
    let mut png = None;
    let mut lang = Lang::Ja;
    let mut size = None;
    let mut scale = 1.0;
    let mut scene = Scene::Layers;
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        let mut value = |name: &str| {
            args.next()
                .cloned()
                .ok_or_else(|| format!("{name} needs a value"))
        };
        let mut pick = |next: Target| {
            if target.is_some_and(|t| t != next) {
                return Err("only one of --panel, --sketch and --gallery can be given".to_owned());
            }
            target = Some(next);
            Ok(())
        };
        match arg.as_str() {
            "--list" => list = true,
            "--panel" => {
                let name = value("--panel")?;
                pick(Target::Panel(
                    Tab::from_key(&name).ok_or_else(|| format!("unknown panel name: {name}"))?,
                ))?;
            }
            "--sketch" => {
                let name = value("--sketch")?;
                let sketch =
                    sketches::find(&name).ok_or_else(|| format!("unknown sketch name: {name}"))?;
                pick(Target::Sketch(sketch.name))?;
            }
            "--gallery" => pick(Target::Gallery)?,
            "--png" => png = Some(PathBuf::from(value("--png")?)),
            "--lang" => {
                let text = value("--lang")?;
                lang = Lang::from_code(&text).ok_or_else(|| format!("unknown language: {text}"))?;
            }
            "--size" => size = Some(parse_size(&value("--size")?)?),
            "--scale" => {
                let text = value("--scale")?;
                scale = text
                    .parse::<f32>()
                    .ok()
                    .filter(|s| s.is_finite() && *s > 0.0 && *s <= MAX_SCALE)
                    .ok_or_else(|| format!("bad scale: {text}"))?;
            }
            "--scene" => {
                scene = match value("--scene")?.as_str() {
                    "empty" => Scene::Empty,
                    "layers" => Scene::Layers,
                    other => return Err(format!("unknown scene: {other}")),
                }
            }
            other => return Err(format!("unknown argument: {other}")),
        }
    }
    if list {
        return Ok(Command::List);
    }
    let target = target.ok_or("one of --panel, --sketch and --gallery is required")?;
    let size = size.unwrap_or_else(|| target.default_size());
    if size[0] * scale > MAX_POINTS || size[1] * scale > MAX_POINTS {
        return Err(format!(
            "size x scale is too large: {}x{} at scale {scale} (each side must be at most {MAX_POINTS})",
            size[0], size[1]
        ));
    }
    Ok(Command::Show(Options {
        target,
        png,
        lang,
        size,
        scale,
        scene,
    }))
}

/// `360x720` の形の大きさ。
fn parse_size(text: &str) -> Result<[f32; 2], String> {
    let bad = || format!("bad size: {text}");
    let (w, h) = text.split_once('x').ok_or_else(bad)?;
    let side = |s: &str| {
        s.parse::<f32>()
            .ok()
            .filter(|v| v.is_finite() && *v >= 1.0 && *v <= MAX_POINTS)
    };
    Ok([side(w).ok_or_else(bad)?, side(h).ok_or_else(bad)?])
}

