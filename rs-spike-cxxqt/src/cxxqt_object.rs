/// The bridge definition for the spike QObject plus the C++ theme
/// image-provider registration hook.
#[cxx_qt::bridge]
pub mod qobject {

    extern "C++" {
        include!("cxx-qt-lib/qstring.h");

        type QString = cxx_qt_lib::QString;
    }

    extern "RustQt" {
        #[qobject]
        #[qml_element]
        #[qproperty(QString, message)]
        #[qproperty(i32, count)]
        type Backend = super::BackendRust;

        #[qinvokable]
        fn greet(self: Pin<&mut Self>);

        #[qinvokable]
        #[cxx_name = "sayHello"]
        fn say_hello(&self);

        #[qsignal]
        fn pinged(self: Pin<&mut Self>, text: &QString);
    }
}

use std::pin::Pin;

use cxx_qt_lib::QString;

/// The Rust struct backing the Backend QObject.
pub struct BackendRust {
    message: QString,
    count: i32,
}

impl Default for BackendRust {
    fn default() -> Self {
        Self {
            message: QString::from("No greeting yet"),
            count: 0,
        }
    }
}

impl qobject::Backend {
    pub fn greet(mut self: Pin<&mut Self>) {
        eprintln!("SPIKE greet slot called (cxx-qt)");
        let count = *self.count() + 1;
        self.as_mut().set_count(count);
        let text = QString::from(format!("Hello from Rust (greet #{count})"));
        self.as_mut().set_message(text.clone());
        self.as_mut().pinged(&text);
    }

    pub fn say_hello(&self) {
        eprintln!("SPIKE sayHello slot called (cxx-qt)");
    }
}
