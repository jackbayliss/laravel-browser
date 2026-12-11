use laravel::testing::prelude::*;
use laravel_browser::Visit;

#[laravel::test]
async fn the_welcome_page_renders_in_a_browser(app: Application) {
    app.visit("/").assert_title("Laravel").assert_see("Let's get started").assert_no_javascript_errors().await;
}
