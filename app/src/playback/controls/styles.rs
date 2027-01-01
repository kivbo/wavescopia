//! Cómo se ve cada barra. Solo dibujan lo que reciben: ni audio, ni ratón.
use gtk::{cairo::Context, gdk::RGBA};

const PAD: f64 = 12.0;

/// Todo lo que un estilo necesita para pintar un cuadro.
pub(super) struct Frame {
    right: f64,
    end: f64,
    y: f64,
    fraction: f64,
    touched: bool,
    motion: Motion,
    color: RGBA,
}

impl Frame {
    pub fn new(
        width: f64,
        height: f64,
        fraction: f64,
        touched: bool,
        motion: Motion,
        color: RGBA,
    ) -> Self {
        let right = width - PAD;
        let end = PAD + (right - PAD) * fraction;
        Self {
            right,
            end,
            y: height - 14.0,
            fraction,
            touched,
            motion,
            color,
        }
    }

    fn paint(&self, cr: &Context, alpha: f64) {
        let c = self.color;
        cr.set_source_rgba(c.red() as f64, c.green() as f64, c.blue() as f64, alpha);
    }

    fn line(&self, cr: &Context, from: (f64, f64), to: (f64, f64), thick: f64, alpha: f64) {
        self.paint(cr, alpha);
        cr.set_line_cap(gtk::cairo::LineCap::Round);
        cr.set_line_width(thick);
        cr.move_to(from.0, from.1);
        cr.line_to(to.0, to.1);
        let _ = cr.stroke();
    }

    /// Pista completa tenue y encima lo ya reproducido.
    fn flat(&self, cr: &Context, thick: f64) {
        self.line(cr, (PAD, self.y), (self.right, self.y), thick, 0.28);
        self.line(cr, (PAD, self.y), (self.end, self.y), thick, 1.0);
    }

    fn knob(&self, cr: &Context, radius: f64) {
        self.paint(cr, 1.0);
        cr.arc(self.end, self.y, radius, 0.0, std::f64::consts::TAU);
        let _ = cr.fill();
    }
}

#[derive(Clone, Copy, Default)]
pub(super) struct Motion {
    amplitude: f64,
    phase: f64,
}

impl Motion {
    /// Avanza un cuadro; `false` si no hay nada que redibujar.
    pub fn step(&mut self, active: bool) -> bool {
        let mut m = *self;
        let target = if active { 1.0 } else { 0.0 };
        if target == 0.0 && m.amplitude == 0.0 {
            return false;
        }
        m.amplitude += (target - m.amplitude) * 0.1;
        if m.amplitude < 0.01 {
            m.amplitude = 0.0;
        }
        m.phase = (m.phase + 0.105) % (std::f64::consts::TAU * 10.0);
        *self = m;
        true
    }
}

pub(super) fn track(cr: &Context, f: &Frame, style: u32) {
    let (y, end, right) = (f.y, f.end, f.right);
    match style {
        // Apple Music: sin tirador y engorda al tocarla.
        1 => f.flat(cr, if f.touched { 15.0 } else { 8.0 }),
        // Clásica: delgada con punto.
        2 => {
            f.flat(cr, 4.0);
            f.knob(cr, 9.0);
        }
        // Android 13: lo reproducido serpentea y se alisa al pausar.
        3 => {
            f.line(cr, (end, y), (right, y), 4.0, 0.28);
            f.paint(cr, 1.0);
            let mut x = PAD;
            cr.move_to(x, y);
            let amplitude = 4.0 * f.motion.amplitude;
            while x < end {
                x = (x + 2.0).min(end);
                let angle = x / 28.0 * std::f64::consts::TAU - f.motion.phase * 3.0;
                cr.line_to(x, y + amplitude * angle.sin());
            }
            let _ = cr.stroke();
            f.line(cr, (end, y - 9.0), (end, y + 9.0), 5.0, 1.0);
        }
        // Material 3: pista gruesa, hueco y tirador vertical.
        4 => {
            f.line(cr, (PAD, y), ((end - 14.0).max(PAD), y), 12.0, 1.0);
            f.line(cr, ((end + 14.0).min(right), y), (right, y), 12.0, 0.28);
            f.line(cr, (end, y - 13.0), (end, y + 13.0), 5.0, 1.0);
        }
        // Onda: la pista gruesa; el punto aparece al acercarse.
        _ => {
            f.flat(cr, 11.0);
            if f.touched {
                f.knob(cr, 9.0);
            }
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct Wave {
    pub height: i32,
    /// Distancia entre crestas.
    gap: f64,
}

/// Panel: barra corta. Franja inferior: barra ancha, con crestas más largas.
pub(super) const PANEL_WAVE: Wave = Wave {
    height: 52,
    gap: 48.0,
};
pub(super) const BAR_WAVE: Wave = Wave {
    height: 46,
    gap: 68.0,
};

/// Las dos capas animadas sobre lo ya reproducido (solo en el estilo Onda).
pub(super) fn wave(cr: &Context, frame: &Frame, wave: Wave) {
    if crate::settings::bar_style() != 0 {
        return;
    }
    let (y, end, fraction) = (frame.y, frame.end, frame.fraction);
    let paint = |alpha| frame.paint(cr, alpha);
    let m = frame.motion;
    // Conforme avanza la canción, la onda crece un poco.
    let grow = fraction.clamp(0.0, 1.0);
    let top = (y - 3.0) * m.amplitude * (0.40 + 0.28 * grow);
    let wave_end = end;
    if top < 0.5 || wave_end - PAD < 8.0 {
        return;
    }
    // Las capas se mueven con ritmos distintos; la opaca queda unos píxeles más baja.
    let gap = wave.gap;
    let edge_slope = 22.5_f64.to_radians().tan();
    let start_fade = top / edge_slope;
    let foreground_top = (top - 5.0).max(0.0);
    let foreground_fade = foreground_top.max(0.5) / edge_slope;
    let faint_length = gap * 3.4;
    let faint_phase = m.phase * 0.72 + 0.7;
    let faint_level_at = |x: f64| {
        let angle = (x / faint_length) * std::f64::consts::TAU - faint_phase;
        0.6 + 0.32 * angle.sin() + 0.08 * (angle * 1.3 + faint_phase).sin()
    };
    let foreground_length = gap * 2.5;
    let foreground_level_at = |x: f64| {
        let angle = (x / foreground_length) * std::f64::consts::TAU - m.phase;
        0.6 + 0.32 * angle.sin() + 0.08 * (angle * 1.3 + m.phase).sin()
    };
    // Entrada y salida curvas, sin esquinas, aunque la onda sea corta.
    let fade = |x: f64, length: f64| {
        let length = length.min((wave_end - PAD) / 2.0);
        let e = ((x - PAD) / length)
            .min((wave_end - x) / length)
            .clamp(0.0, 1.0);
        e * e * (3.0 - 2.0 * e)
    };
    let layer = |height: f64, length: f64, level: &dyn Fn(f64) -> f64, alpha: f64| {
        cr.move_to(PAD, y);
        let mut x = PAD;
        // El último punto cae justo en el final, sin escalón.
        while x < wave_end {
            x = (x + 3.0).min(wave_end);
            cr.line_to(x, y - height * level(x) * fade(x, length));
        }
        cr.close_path();
        paint(alpha);
        let _ = cr.fill();
    };
    layer(top, start_fade, &faint_level_at, 0.35);
    layer(foreground_top, foreground_fade, &foreground_level_at, 1.0);
}
