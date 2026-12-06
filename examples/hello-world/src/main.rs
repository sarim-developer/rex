use rex::prelude::*;

#[component]
pub fn Greeting(name: String) -> Element {
    view! { <h1>{format!("Hello, {name}!")}</h1> }
}

#[component]
pub fn Home() -> Element {
    view! {
        <main class="container">
            <Greeting name="REX" />
            <p>"A Rust-native component tree, rendered by REX."</p>
        </main>
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let tree = rex::render_component::<Home>(HomeProps {});
    println!("{}", rex::render_to_string(&tree)?);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hello_world_uses_rex_component_and_html_engines() {
        let tree = rex::render_component::<Home>(HomeProps {});
        assert!(matches!(tree, VNode::Component(_)));
        assert_eq!(rex::render_to_string(&tree).unwrap(), "<main class=\"container\"><h1>Hello, REX!</h1><p>A Rust-native component tree, rendered by REX.</p></main>");
    }
}
