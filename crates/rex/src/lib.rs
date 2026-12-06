//! REX's initial component and virtual DOM foundation.
//!
//! ```
//! use rex::prelude::*;
//! #[component]
//! fn Greeting(name: String) -> Element {
//!     view! { <h1>{format!("Hello, {name}!")}</h1> }
//! }
//! let tree = view! { <Greeting name="REX" /> };
//! assert_eq!(rex::render_to_string(&tree).unwrap(), "<h1>Hello, REX!</h1>");
//! ```
//!
//! Required properties are checked by Rust:
//! ```compile_fail
//! use rex::prelude::*;
//! #[component]
//! fn Greeting(name: String) -> Element { view! { <p>{name}</p> } }
//! let tree = view! { <Greeting /> };
//! ```
//!
//! Unknown properties are rejected:
//! ```compile_fail
//! use rex::prelude::*;
//! #[component]
//! fn Greeting(name: String) -> Element { view! { <p>{name}</p> } }
//! let tree = view! { <Greeting name="REX" typo="invalid" /> };
//! ```
//!
//! Property types are checked:
//! ```compile_fail
//! use rex::prelude::*;
//! #[component]
//! fn Greeting(name: String) -> Element { view! { <p>{name}</p> } }
//! let tree = view! { <Greeting name={42_u32} /> };
//! ```
//!
//! Mismatched markup is rejected at the macro callsite:
//! ```compile_fail
//! use rex::prelude::*;
//! let tree = view! { <main></section> };
//! ```
//!
//! Event callbacks are Rust closures and do not become serialized HTML attributes:
//! ```
//! use rex::prelude::*;
//! let tree = view! { <button on:click={|event| event.prevent_default()}>"Click"</button> };
//! assert_eq!(rex::render_to_string(&tree).unwrap(), "<button>Click</button>");
//! ```
//! Persistent file layouts have a required children outlet and optional layout context.
//!
//! ```
//! use rex::prelude::*;
//! #[layout]
//! pub fn Layout(children: Element, layout: LayoutContext) -> Element {
//!     let count = layout.state("count", || 0usize).unwrap();
//!     let increment = count.clone();
//!     view! {
//!         <section>
//!             <button on:click={move |_| increment.update(|n| *n += 1).unwrap()}>{count.get()}</button>
//!             <div>{children}</div>
//!         </section>
//!     }
//! }
//! ```
//!
//! The macro rejects missing children:
//! ```compile_fail
//! use rex::prelude::*;
//! #[layout]
//! pub fn Layout(layout: LayoutContext) -> Element { view! {} }
//! ```
extern crate self as rex;
pub use rex_core::{render_component, Component, Element};
pub use rex_macros::{component, layout, page, view};
pub use rex_reactive as reactive;
pub use rex_render::{render_hydratable, render_to_string, RenderError};
pub use rex_router as router;
pub use rex_vdom as vdom;

pub mod prelude {
    pub use crate::{component, layout, page, view, Component, Element};
    pub use rex_reactive::{
        ErrorInfo, Memo, Resource, ResourceState, Runtime, Scope, Signal, ViewContext,
    };
    pub use rex_router::{LayoutContext, LayoutState, Link, LinkProps, RouteContext};
    pub use rex_vdom::{EventHandler, IntoVNode, UiEvent, VElement, VNode};
}

#[cfg(target_arch = "wasm32")]
pub use rex_client as client;
#[cfg(target_arch = "wasm32")]
pub use rex_dom as dom;

pub use rex_router::{LayoutContext, LayoutState};
