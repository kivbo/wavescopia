#[derive(Default, Clone, Copy, PartialEq, Debug)]
pub enum Repeat {
    #[default]
    Off,
    All,
    One,
}

/// Cola de reproducción: las canciones y el orden en que suenan.
pub struct Queue<T> {
    items: Vec<T>,
    order: Vec<usize>,
    at: usize,
    pub shuffle: bool,
    pub repeat: Repeat,
}

impl<T> Default for Queue<T> {
    fn default() -> Self {
        Self {
            items: Vec::new(),
            order: Vec::new(),
            at: 0,
            shuffle: false,
            repeat: Repeat::Off,
        }
    }
}

impl<T> Queue<T> {
    pub fn set(&mut self, items: Vec<T>, index: usize) {
        self.items = items;
        self.reorder(index);
    }

    pub fn set_shuffle(&mut self, shuffle: bool) {
        let current = self.index();
        self.shuffle = shuffle;
        self.reorder(current);
    }

    /// Al mezclar, la canción actual queda primero y las demás después.
    fn reorder(&mut self, current: usize) {
        let current = current.min(self.items.len().saturating_sub(1));
        self.order = (0..self.items.len()).collect();
        self.at = current;
        if self.shuffle && !self.order.is_empty() {
            self.order.swap(0, current);
            self.at = 0;
            let time = std::time::UNIX_EPOCH.elapsed().unwrap_or_default();
            let mut seed = time.as_nanos() as u64 | 1;
            for i in (2..self.order.len()).rev() {
                seed ^= seed << 13;
                seed ^= seed >> 7;
                seed ^= seed << 17;
                self.order.swap(i, 1 + (seed % i as u64) as usize);
            }
        }
    }

    pub fn items(&self) -> &[T] {
        &self.items
    }

    pub fn index(&self) -> usize {
        self.order.get(self.at).copied().unwrap_or(0)
    }

    pub fn current(&self) -> Option<&T> {
        self.items.get(self.index())
    }

    fn target(&self, delta: isize) -> Option<usize> {
        let len = self.order.len() as isize;
        let next = self.at as isize + delta;
        match self.repeat {
            _ if len == 0 => None,
            Repeat::Off => (0..len).contains(&next).then_some(next as usize),
            _ => Some(next.rem_euclid(len) as usize),
        }
    }

    pub fn upcoming(&self) -> Option<&T> {
        self.target(1).map(|i| &self.items[self.order[i]])
    }

    /// Lo que sonará cuando acabe la canción actual.
    pub fn following(&self) -> Option<&T> {
        match self.repeat {
            Repeat::One => self.current(),
            _ => self.upcoming(),
        }
    }

    /// Lo que sigue en orden de reproducción, con la posición de cada una.
    pub fn after(&self, limit: usize) -> impl Iterator<Item = (usize, &T)> {
        let order = self.order.iter().enumerate().skip(self.at + 1).take(limit);
        order.map(|(at, &i)| (at, &self.items[i]))
    }

    pub fn jump(&mut self, at: usize) -> bool {
        let valid = at < self.order.len();
        if valid {
            self.at = at;
        }
        valid
    }

    /// Quita una canción que aún no suena.
    pub fn remove(&mut self, at: usize) {
        if at <= self.at || at >= self.order.len() {
            return;
        }
        let gone = self.order.remove(at);
        self.items.remove(gone);
        for i in self.order.iter_mut().filter(|i| **i > gone) {
            *i -= 1;
        }
    }

    /// Salto pedido por la persona.
    pub fn step(&mut self, delta: isize) -> bool {
        let target = self.target(delta);
        self.at = target.unwrap_or(self.at);
        target.is_some()
    }

    /// Fin natural de una canción.
    pub fn advance(&mut self) -> bool {
        (self.repeat == Repeat::One && !self.items.is_empty()) || self.step(1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remove_and_jump() {
        let mut q = Queue::default();
        q.set(vec![1, 2, 3, 4], 1);
        q.remove(0);
        q.remove(2);
        assert_eq!(q.after(9).map(|x| *x.1).collect::<Vec<_>>(), [4]);
        assert!(q.jump(2) && !q.jump(3));
        assert_eq!(q.current(), Some(&4));
    }

    #[test]
    fn repeat_and_shuffle() {
        let mut q = Queue::default();
        q.set(vec![10, 20, 30], 1);
        assert!(q.step(1) && !q.step(1));
        q.repeat = Repeat::All;
        assert!(q.step(1));
        assert_eq!(q.current(), Some(&10));
        q.set_shuffle(true);
        assert_eq!(q.current(), Some(&10));
        let mut seen = vec![10];
        for _ in 0..2 {
            q.step(1);
            seen.push(*q.current().unwrap());
        }
        seen.sort();
        assert_eq!(seen, [10, 20, 30]);
    }
}
