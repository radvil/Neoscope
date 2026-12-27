use std::cell::RefCell;
use std::rc::Rc;

use qtbridge::{qobject, QApp};

pub struct Backend {
    message: String,
    count: i32,
}

impl Default for Backend {
    fn default() -> Self {
        Self {
            message: "No greeting yet".to_string(),
            count: 0,
        }
    }
}

#[qobject]
impl Backend {
    qproperty!("message", Member = message, Notify = message_changed);
    qproperty!("count", Member = count, Notify = count_changed);

    #[qsignal]
    fn message_changed(&mut self);

    #[qsignal]
    fn count_changed(&mut self);

    #[qsignal]
    fn pinged(&mut self, text: String);

    #[qslot]
    fn greet(&mut self) {
        eprintln!("SPIKE greet slot called");
        self.count = self.count.saturating_add(1);
        self.message = format!("Hello from Rust (greet #{})", self.count);
        let text = self.message.clone();
        self.message_changed();
        self.count_changed();
        self.pinged(text);
    }

    #[qslot]
    fn say_hello(&self) {
        println!("Hello from Rust (say_hello slot)");
    }
}

fn main() {
    // Dev-only spike: load Main QML straight from the source tree so the
    // Loader in Main.qml can resolve the sibling PluginPanel.qml.
    let main_qml = format!("file://{}/src/qml/Main.qml", env!("CARGO_MANIFEST_DIR"));
    eprintln!("SPIKE loading {main_qml}");
    let backend = Rc::new(RefCell::new(Backend::default()));

    QApp::new()
        .application_name("bridge_spike")
        .set_initial_object("backend", backend)
        .load_qml_from_file(&main_qml)
        .run();
}
