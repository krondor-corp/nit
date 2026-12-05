//! [`ReviewsPage`] — a worker's reviews tab: its reviews, the newest
//! first; or, one opened, the threads in it.

use nit_api::reviews::ReviewInfo;

pub struct ReviewsPage {
    pub reviews: Vec<ReviewInfo>,
    /// The cursor in the reviews.
    pub at: usize,
    /// The review opened, by its place in `reviews`.
    pub open: Option<usize>,
    /// The cursor in the opened review's threads.
    pub thread_at: usize,
}

impl ReviewsPage {
    pub fn new(reviews: Vec<ReviewInfo>) -> Self {
        Self {
            reviews,
            at: 0,
            open: None,
            thread_at: 0,
        }
    }

    /// The opened review, if one is.
    pub fn opened(&self) -> Option<&ReviewInfo> {
        self.reviews.get(self.open?)
    }

    /// The id of the thread under the cursor, in the opened review.
    pub fn thread(&self) -> Option<&str> {
        self.opened()?
            .threads
            .get(self.thread_at)
            .map(String::as_str)
    }

    pub fn move_by(&mut self, by: isize) {
        match self.opened() {
            Some(review) => {
                let last = review.threads.len().saturating_sub(1);
                self.thread_at = self.thread_at.saturating_add_signed(by).min(last);
            }
            None => {
                let last = self.reviews.len().saturating_sub(1);
                self.at = self.at.saturating_add_signed(by).min(last);
            }
        }
    }

    /// Open the review under the cursor; whether there was one.
    pub fn open_here(&mut self) -> bool {
        if self.at >= self.reviews.len() {
            return false;
        }
        self.open = Some(self.at);
        self.thread_at = 0;
        true
    }

    /// A newer read of the same worker's reviews: the cursor, and the one
    /// opened, stay on the same reviews.
    pub fn keep_place(&mut self, was: &ReviewsPage) {
        let find = |at: usize| {
            let id = &was.reviews.get(at)?.id;
            self.reviews.iter().position(|r| &r.id == id)
        };
        self.at = find(was.at).unwrap_or(0);
        self.open = was.open.and_then(find);
        self.thread_at = was.thread_at;
        self.move_by(0);
    }
}
