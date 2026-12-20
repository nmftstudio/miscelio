#![allow(deprecated)]
//! Micelio: simulación de hifas (estilo Physarum) que fructifica y muta.
//! - Cada punta de hifa lleva un genoma; al ramificar, el hijo hereda con deriva leve
//!   y, rara vez, con una mutación fuerte.
//! - Cada tanto aparece un cuerpo fructífero; al madurar libera esporas (cepa nueva, mutada)
//!   y al morir devuelve nutrientes al suelo.
//! - Click / arrastrar: siembra nutrientes.

use std::cell::RefCell;
use std::f32::consts::PI;
use std::rc::Rc;

use wasm_bindgen::prelude::*;
use wasm_bindgen::Clamped;
use web_sys::{CanvasRenderingContext2d, HtmlCanvasElement, ImageData, MouseEvent};

const W: usize = 800;
const H: usize = 500;
const MAX_AGENTS: usize = 150_000;
const DT: f32 = 1.0 / 60.0;

// ---------- RNG (xorshift32, sin dependencias) ----------
struct Rng(u32);
impl Rng {
    fn next(&mut self) -> u32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        x
    }
    fn f(&mut self) -> f32 {
        (self.next() >> 8) as f32 / 16_777_216.0
    }
}

// ---------- Genoma ----------
#[derive(Clone, Copy)]
struct Genome {
    sa: f32,     // ángulo de los sensores
    sd: f32,     // distancia de los sensores
    turn: f32,   // agilidad de giro
    speed: f32,  // velocidad de crecimiento
    branch: f32, // probabilidad de ramificar
    hue: f32,    // tinte de la cepa (0..360)
}

fn jitter(v: f32, rng: &mut Rng, amt: f32, lo: f32, hi: f32) -> f32 {
    (v * (1.0 + (rng.f() - 0.5) * 2.0 * amt)).clamp(lo, hi)
}

impl Genome {
    fn base() -> Self {
        Genome { sa: 0.5, sd: 9.0, turn: 0.35, speed: 1.0, branch: 0.012, hue: 45.0 }
    }
    fn mutate(&self, rng: &mut Rng, amt: f32) -> Self {
        Genome {
            sa: jitter(self.sa, rng, amt, 0.2, 1.2),
            sd: jitter(self.sd, rng, amt, 4.0, 18.0),
            turn: jitter(self.turn, rng, amt, 0.1, 0.9),
            speed: jitter(self.speed, rng, amt, 0.6, 1.6),
            branch: jitter(self.branch, rng, amt, 0.004, 0.03),
            hue: (self.hue + (rng.f() - 0.5) * 2.0 * amt * 120.0).clamp(0.0, 360.0),
        }
    }
}

struct Agent {
    x: f32,
    y: f32,
    a: f32,
    g: Genome,
}

struct Fruit {
    x: f32,
    y: f32,
    age: f32,
    life: f32,
    g: Genome,
    spored: bool,
}

fn hsl(h: f32, s: f32, l: f32) -> [f32; 3] {
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let hp = h / 60.0;
    let x = c * (1.0 - (hp % 2.0 - 1.0).abs());
    let (r, g, b) = match hp as i32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = l - c / 2.0;
    [(r + m) * 255.0, (g + m) * 255.0, (b + m) * 255.0]
}

// ---------- Mundo ----------
struct World {
    trail: Vec<f32>,
    tmp: Vec<f32>,
    hue: Vec<f32>,
    food: Vec<f32>,
    agents: Vec<Agent>,
    fruits: Vec<Fruit>,
    rng: Rng,
    time: f32,
    next_fruit: f32,
    pix: Vec<u8>,
    lut: Vec<[f32; 3]>,
    down: bool,
}

impl World {
    fn new() -> Self {
        let seed = (js_sys::Math::random() * 4_294_967_295.0) as u32 | 1;
        let cream = [236.0, 229.0, 210.0];
        let lut = (0..=360)
            .map(|h| {
                let t = hsl(h as f32, 0.6, 0.6);
                [
                    cream[0] * 0.5 + t[0] * 0.5,
                    cream[1] * 0.5 + t[1] * 0.5,
                    cream[2] * 0.5 + t[2] * 0.5,
                ]
            })
            .collect();
        let mut w = World {
            trail: vec![0.0; W * H],
            tmp: vec![0.0; W * H],
            hue: vec![45.0; W * H],
            food: vec![0.0; W * H],
            agents: Vec::new(),
            fruits: Vec::new(),
            rng: Rng(seed),
            time: 0.0,
            next_fruit: 18.0,
            pix: vec![255; W * H * 4],
            lut,
            down: false,
        };
        for _ in 0..12 {
            let (x, y) = (w.rng.f() * W as f32, w.rng.f() * H as f32);
            w.add_food(x, y, 16.0, 2.5);
        }
        w.seed_agents(W as f32 / 2.0, H as f32 / 2.0, 40, Genome::base(), 4.0);
        w
    }

    fn seed_agents(&mut self, x: f32, y: f32, n: usize, g: Genome, spread: f32) {
        for _ in 0..n {
            if self.agents.len() >= MAX_AGENTS {
                break;
            }
            let a = self.rng.f() * 2.0 * PI;
            let r = self.rng.f() * spread;
            self.agents.push(Agent { x: x + a.cos() * r, y: y + a.sin() * r, a, g });
        }
    }

    fn add_food(&mut self, cx: f32, cy: f32, r: f32, amt: f32) {
        let (x0, x1) = ((cx - r).floor() as i32, (cx + r).ceil() as i32);
        let (y0, y1) = ((cy - r).floor() as i32, (cy + r).ceil() as i32);
        for y in y0..=y1 {
            for x in x0..=x1 {
                let d = ((x as f32 - cx).powi(2) + (y as f32 - cy).powi(2)).sqrt();
                if d <= r {
                    let i = (y.rem_euclid(H as i32) as usize) * W + x.rem_euclid(W as i32) as usize;
                    self.food[i] = (self.food[i] + amt * (1.0 - d / r)).min(4.0);
                }
            }
        }
    }

    #[inline]
    fn sense(&self, x: f32, y: f32, a: f32, d: f32) -> f32 {
        let sx = x + a.cos() * d;
        let sy = y + a.sin() * d;
        let xi = (sx as i32).rem_euclid(W as i32) as usize;
        let yi = (sy as i32).rem_euclid(H as i32) as usize;
        let i = yi * W + xi;
        self.trail[i] + self.food[i] * 2.0
    }

    fn step_agents(&mut self) {
        let mut agents = std::mem::take(&mut self.agents);
        let mut born: Vec<Agent> = Vec::new();
        let (wf, hf) = (W as f32, H as f32);
        let mut i = 0;
        while i < agents.len() {
            let total = agents.len() + born.len();
            let ag = &mut agents[i];
            let g = ag.g;

            // sensar y girar
            let fl = self.sense(ag.x, ag.y, ag.a - g.sa, g.sd);
            let fc = self.sense(ag.x, ag.y, ag.a, g.sd);
            let fr = self.sense(ag.x, ag.y, ag.a + g.sa, g.sd);
            let r = self.rng.f();
            if fc > fl && fc > fr {
                // seguir recto
            } else if fc < fl && fc < fr {
                ag.a += (r - 0.5) * 2.0 * g.turn;
            } else if fl > fr {
                ag.a -= g.turn * r;
            } else if fr > fl {
                ag.a += g.turn * r;
            }
            ag.a += (self.rng.f() - 0.5) * 0.15;

            // avanzar (con wrap)
            ag.x += ag.a.cos() * g.speed;
            ag.y += ag.a.sin() * g.speed;
            if ag.x < 0.0 { ag.x += wf } else if ag.x >= wf { ag.x -= wf }
            if ag.y < 0.0 { ag.y += hf } else if ag.y >= hf { ag.y -= hf }
            let idx = (ag.y as usize).min(H - 1) * W + (ag.x as usize).min(W - 1);

            // depositar rastro y comer
            let food = self.food[idx];
            let t = self.trail[idx];
            self.trail[idx] = (t + 0.6 + food * 0.8).min(8.0);
            self.hue[idx] = if t < 1.0 { g.hue } else { self.hue[idx] * 0.7 + g.hue * 0.3 };
            self.food[idx] = (food - 0.02).max(0.0);

            // ramificar (con deriva genética y mutación rara pero fuerte)
            if total < MAX_AGENTS
                && self.rng.f() < g.branch * (1.0 + food * 4.0)
            {
                let amt = if self.rng.f() < 0.02 { 0.35 } else { 0.03 };
                let side = if self.rng.f() < 0.5 { -1.0 } else { 1.0 };
                let a = ag.a + side * (0.5 + self.rng.f() * 0.5);
                let child = g.mutate(&mut self.rng, amt);
                born.push(Agent { x: ag.x, y: ag.y, a, g: child });
            }

            // muerte: vejez al azar o ahogada en zona saturada
            let die_p = 0.006 + if t > 5.0 { 0.03 } else { 0.0 };
            if self.rng.f() < die_p {
                agents.swap_remove(i);
            } else {
                i += 1;
            }
        }
        agents.extend(born);
        self.agents = agents;

        // si la colonia se extingue, rebrota desde una espora
        if self.agents.len() < 20 {
            let (x, y) = (self.rng.f() * W as f32, self.rng.f() * H as f32);
            let g = Genome::base().mutate(&mut self.rng, 0.3);
            self.seed_agents(x, y, 30, g, 4.0);
        }
    }

    fn diffuse(&mut self) {
        for y in 0..H {
            let ym = ((y + H - 1) % H) * W;
            let yc = y * W;
            let yp = ((y + 1) % H) * W;
            for x in 0..W {
                let xm = (x + W - 1) % W;
                let xp = (x + 1) % W;
                let s = self.trail[ym + xm] + self.trail[ym + x] + self.trail[ym + xp]
                    + self.trail[yc + xm] + self.trail[yc + x] + self.trail[yc + xp]
                    + self.trail[yp + xm] + self.trail[yp + x] + self.trail[yp + xp];
                let t = self.trail[yc + x];
                self.tmp[yc + x] = (t * 0.5 + (s / 9.0) * 0.5) * 0.965;
            }
        }
        std::mem::swap(&mut self.trail, &mut self.tmp);
    }

    fn spawn_fruit(&mut self) {
        // elegir el punto más denso entre varias muestras
        let (mut bx, mut by, mut bt) = (W as f32 / 2.0, H as f32 / 2.0, -1.0);
        for _ in 0..64 {
            let x = 30.0 + self.rng.f() * (W as f32 - 60.0);
            let y = 50.0 + self.rng.f() * (H as f32 - 70.0);
            let t = self.trail[y as usize * W + x as usize];
            if t > bt {
                bt = t;
                bx = x;
                by = y;
            }
        }
        // heredar el genoma de las hifas cercanas (la más próxima de una muestra)
        let mut g = Genome::base();
        let mut best = f32::MAX;
        for ag in self.agents.iter().step_by(37) {
            let d = (ag.x - bx).powi(2) + (ag.y - by).powi(2);
            if d < best {
                best = d;
                g = ag.g;
            }
        }
        self.fruits.push(Fruit { x: bx, y: by, age: 0.0, life: 16.0, g, spored: false });
    }

    fn release_spores(&mut self, f: &Fruit) {
        // cepa nueva: mutación fuerte + salto de tinte
        let mut g = f.g.mutate(&mut self.rng, 0.25);
        g.hue = (g.hue + (self.rng.f() - 0.5) * 140.0).clamp(0.0, 360.0);
        for _ in 0..6 {
            let x = f.x + (self.rng.f() - 0.5) * 120.0;
            let y = f.y + self.rng.f() * 40.0;
            let gg = g.mutate(&mut self.rng, 0.08);
            self.seed_agents(x, y, 40, gg, 3.0);
        }
    }

    fn update_fruits(&mut self) {
        if self.time >= self.next_fruit {
            self.spawn_fruit();
            self.next_fruit = self.time + 20.0 + self.rng.f() * 15.0;
        }
        let mut fruits = std::mem::take(&mut self.fruits);
        for f in fruits.iter_mut() {
            f.age += DT;
            if !f.spored && f.age / f.life >= 0.7 {
                f.spored = true;
                self.release_spores(f);
            }
        }
        let mut dead = Vec::new();
        fruits.retain(|f| {
            if f.age >= f.life {
                dead.push((f.x, f.y));
                false
            } else {
                true
            }
        });
        for (x, y) in dead {
            self.add_food(x, y, 14.0, 3.0); // el hongo devuelve nutrientes
        }
        self.fruits = fruits;
    }

    fn render_pixels(&mut self) {
        let bg = [12.0, 10.0, 8.0];
        let amber = [70.0, 45.0, 14.0];
        for i in 0..W * H {
            let v = (self.trail[i] / 4.0).min(1.0).sqrt();
            let f = self.food[i].min(1.0) * 0.6;
            let tint = self.lut[(self.hue[i] as usize).min(360)];
            let o = i * 4;
            for c in 0..3 {
                let base = bg[c] * (1.0 - f) + amber[c] * f;
                self.pix[o + c] = (base * (1.0 - v) + tint[c] * v) as u8;
            }
            self.pix[o + 3] = 255;
        }
    }

    fn frame(&mut self, ctx: &CanvasRenderingContext2d) -> Result<(), JsValue> {
        self.time += DT;
        self.step_agents();
        self.step_agents();
        self.diffuse();
        self.update_fruits();
        self.render_pixels();
        let img = ImageData::new_with_u8_clamped_array_and_sh(Clamped(&self.pix), W as u32, H as u32)?;
        ctx.put_image_data(&img, 0.0, 0.0)?;
        for f in &self.fruits {
            draw_fruit(ctx, f);
        }
        Ok(())
    }
}

// ---------- Cuerpo fructífero ----------
fn draw_fruit(ctx: &CanvasRenderingContext2d, f: &Fruit) {
    let t = (f.age / f.life).clamp(0.0, 1.0);
    let grow = (t / 0.55).min(1.0);
    let grow = grow * grow * (3.0 - 2.0 * grow);
    let fade = if t > 0.8 { 1.0 - (t - 0.8) / 0.2 } else { 1.0 };
    let (x, y) = (f.x as f64, f.y as f64);
    let sh = (30.0 * grow) as f64; // alto del tallo
    let sw = (2.0 + 2.0 * grow) as f64; // ancho del tallo
    let r = (3.0 + 13.0 * grow) as f64; // radio del sombrero
    let blue = ((t - 0.35) * 1.4).clamp(0.0, 0.85) as f64; // moretón azulado

    ctx.set_global_alpha(fade as f64);

    // tallo
    ctx.set_fill_style(&JsValue::from_str("#e8dfc8"));
    ctx.fill_rect(x - sw / 2.0, y - sh, sw, sh);
    ctx.set_fill_style(&JsValue::from_str(&format!("rgba(70,130,225,{})", blue * 0.7)));
    ctx.fill_rect(x - sw / 2.0, y - sh * 0.7, sw, sh * 0.7);

    // sombrero
    ctx.begin_path();
    let _ = ctx.ellipse(x, y - sh, r, r * 0.62, 0.0, PI as f64, 2.0 * PI as f64);
    ctx.close_path();
    ctx.set_fill_style(&JsValue::from_str("hsl(32,72%,46%)"));
    ctx.fill();

    // laminillas
    ctx.set_fill_style(&JsValue::from_str("rgba(45,25,55,0.75)"));
    ctx.fill_rect(x - r, y - sh - 0.5, r * 2.0, 1.4);

    // borde azulado donde se lastima
    ctx.begin_path();
    let _ = ctx.ellipse(x, y - sh, r * 0.88, r * 0.55, 0.0, PI as f64 * 1.05, PI as f64 * 1.45);
    ctx.set_stroke_style(&JsValue::from_str(&format!("rgba(60,120,235,{})", blue)));
    ctx.set_line_width(1.6);
    ctx.stroke();

    ctx.set_global_alpha(1.0);
}

// ---------- Arranque ----------
fn request_animation_frame(f: &Closure<dyn FnMut()>) {
    web_sys::window()
        .unwrap()
        .request_animation_frame(f.as_ref().unchecked_ref())
        .unwrap();
}

#[wasm_bindgen(start)]
pub fn start() -> Result<(), JsValue> {
    let document = web_sys::window().unwrap().document().unwrap();
    let canvas: HtmlCanvasElement = document.get_element_by_id("c").unwrap().dyn_into()?;
    canvas.set_width(W as u32);
    canvas.set_height(H as u32);
    let ctx: CanvasRenderingContext2d = canvas.get_context("2d")?.unwrap().dyn_into()?;
    let world = Rc::new(RefCell::new(World::new()));

    // puntero: sembrar nutrientes
    {
        let world = world.clone();
        let canvas2 = canvas.clone();
        let handler = Closure::<dyn FnMut(MouseEvent)>::new(move |e: MouseEvent| {
            let rect = canvas2.get_bounding_client_rect();
            let x = ((e.client_x() as f64 - rect.left()) / rect.width() * W as f64) as f32;
            let y = ((e.client_y() as f64 - rect.top()) / rect.height() * H as f64) as f32;
            let mut w = world.borrow_mut();
            match e.type_().as_str() {
                "pointerdown" => {
                    w.down = true;
                    w.add_food(x, y, 12.0, 3.0);
                }
                "pointermove" => {
                    if w.down {
                        w.add_food(x, y, 8.0, 1.5);
                    }
                }
                _ => w.down = false,
            }
        });
        for ev in ["pointerdown", "pointermove", "pointerup", "pointerleave"] {
            canvas.add_event_listener_with_callback(ev, handler.as_ref().unchecked_ref())?;
        }
        handler.forget();
    }

    // loop de animación
    let f: Rc<RefCell<Option<Closure<dyn FnMut()>>>> = Rc::new(RefCell::new(None));
    let g = f.clone();
    *g.borrow_mut() = Some(Closure::<dyn FnMut()>::new(move || {
        let _ = world.borrow_mut().frame(&ctx);
        request_animation_frame(f.borrow().as_ref().unwrap());
    }));
    request_animation_frame(g.borrow().as_ref().unwrap());
    Ok(())
}
