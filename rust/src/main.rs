//! Chess Tutor: a native desktop chess coach. Stockfish analyses, Claude explains.
//!
//! This file opens the window and joins it to Stockfish, Claude, the network and the disk, each of
//! which works on a thread of its own.
#![cfg_attr(windows, windows_subsystem = "windows")]

mod app;
mod badge;
mod board;
mod board3d;
mod book;
mod chess;
mod chesscom;
mod coach;
mod engine;
mod look;
mod openings;
mod review_page;
mod system;
mod view;

use std::{
    path::PathBuf,
    sync::mpsc::{Receiver, Sender, channel},
    thread,
    time::{SystemTime, UNIX_EPOCH},
};

use eframe::egui::{self, vec2};

use app::{App, Errand, ErrandNews, Order};
use coach::claude::{self, Claude, Route};
use engine::{
    host::{self, Engine},
    install,
};

enum News {
    Engine(host::News),
    Claude(claude::News),
    Errand(ErrandNews),
}

/// Reports news to the window, and wakes it.
#[derive(Clone)]
struct Teller {
    news: Sender<News>,
    ctx: egui::Context,
}

impl Teller {
    fn tell(&self, news: News) {
        // The window may have closed.
        let _ = self.news.send(news);
        self.ctx.request_repaint();
    }
}

struct Window {
    app: App,
    dir: PathBuf,
    news: Receiver<News>,
    teller: Teller,
    engine: Engine,
    claude: Claude,
}

impl Window {
    fn new(ctx: &egui::Context) -> Self {
        egui_extras::install_image_loaders(ctx);
        look::install(ctx);
        let dir = system::data_dir();
        let (tx, news) = channel();
        let teller = Teller { news: tx, ctx: ctx.clone() };
        let route = Route::find();
        let seed = SystemTime::now().duration_since(UNIX_EPOCH).map_or(1, |d| d.as_nanos() as u64);
        let app = App::new(book::Book::load(), system::Settings::load(&dir), route.label(), seed);
        let engine = Engine::start({
            let teller = teller.clone();
            move |n| teller.tell(News::Engine(n))
        });
        let claude = Claude::new(route, dir.clone(), {
            let teller = teller.clone();
            move |n| teller.tell(News::Claude(n))
        });
        Self { app, dir, news, teller, engine, claude }
    }

    fn carry_out(&self, order: Order) {
        match order {
            Order::Engine(job) => self.engine.send(job),
            Order::Ask { seq, prompt } => self.claude.ask(seq, prompt),
            Order::Save => self.app.settings.save(&self.dir),
            Order::Errand(errand) => {
                let (dir, teller) = (self.dir.clone(), self.teller.clone());
                thread::spawn(move || run_errand(errand, &dir, |n| teller.tell(News::Errand(n))));
            }
        }
    }
}

fn run_errand(errand: Errand, dir: &std::path::Path, tell: impl Fn(ErrandNews)) {
    match errand {
        Errand::FindEngine => tell(ErrandNews::Found(install::find(dir))),
        Errand::InstallEngine => tell(ErrandNews::Installed(install::install(dir))),
        Errand::Player(user) => match chesscom::months(&user) {
            Ok(months) => {
                let newest = months[0].clone();
                tell(ErrandNews::Months(months));
                tell(ErrandNews::Games(chesscom::games(&newest)));
            }
            Err(why) => tell(ErrandNews::Games(Err(why))),
        },
        Errand::Month(url) => tell(ErrandNews::Games(chesscom::games(&url))),
    }
}

impl eframe::App for Window {
    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        while let Ok(news) = self.news.try_recv() {
            match news {
                News::Engine(n) => self.app.on_engine(n),
                News::Claude(n) => self.app.on_claude(n),
                News::Errand(n) => self.app.on_errand(n),
            }
        }
        self.app.today = system::today();
        view::show(ui, &mut self.app);
        for order in std::mem::take(&mut self.app.orders) {
            self.carry_out(order);
        }
    }
}

fn main() -> eframe::Result {
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../assets/tutor.png")).unwrap_or_default();
    let viewport = egui::ViewportBuilder::default()
        .with_inner_size(vec2(1220.0, 800.0))
        .with_min_inner_size(vec2(960.0, 640.0))
        .with_icon(icon);
    let options = eframe::NativeOptions { viewport, ..Default::default() };
    eframe::run_native(
        "Chess Tutor",
        options,
        Box::new(|cc| {
            board3d::install(cc);
            Ok(Box::new(Window::new(&cc.egui_ctx)))
        }),
    )
}
