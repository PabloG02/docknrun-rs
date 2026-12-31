use gpui_kit::component::{
    ActiveTheme as _, Icon, IconName, Sizable as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    scroll::ScrollableElement as _,
    spinner::Spinner,
    tag::Tag,
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    Context, InteractiveElement as _, IntoElement, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, Window, div, px,
};

use crate::state::{AppPage, JobStatus};
use crate::views::app::DocknrunApp;

impl DocknrunApp {
    /// Full-page Multi-Run Job Console.
    pub fn render_jobs_page(&self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let selected_id = self
            .selected_job_id
            .clone()
            .or_else(|| self.jobs.first().map(|j| j.id.clone()));

        let selected_job = selected_id
            .as_deref()
            .and_then(|id| self.jobs.iter().find(|j| j.id == id));

        h_flex()
            .size_full()
            .overflow_hidden()
            // Left: Job List
            .child(
                v_flex()
                    .w(px(300.))
                    .flex_shrink_0()
                    .h_full()
                    .border_r_1()
                    .border_color(cx.theme().border)
                    .bg(cx.theme().sidebar.opacity(0.4))
                    .child(
                        h_flex()
                            .px_3()
                            .py_2p5()
                            .justify_between()
                            .items_center()
                            .border_b_1()
                            .border_color(cx.theme().border)
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                    .child(format!("Jobs ({})", self.jobs.len())),
                            )
                            .when(self.jobs.iter().any(|j| !j.status.is_running()), |this| {
                                this.child(
                                    Button::new("jobs-clear-done")
                                        .ghost()
                                        .xsmall()
                                        .label("Clear Finished")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.clear_finished_jobs(cx);
                                        })),
                                )
                            }),
                    )
                    .child(if self.jobs.is_empty() {
                        v_flex()
                            .flex_1()
                            .items_center()
                            .justify_center()
                            .p_5()
                            .gap_2()
                            .text_color(cx.theme().muted_foreground)
                            .child(Icon::new(IconName::SquareTerminal).large())
                            .child(div().text_sm().child("No jobs launched yet"))
                            .child(
                                div()
                                    .text_xs()
                                    .text_center()
                                    .child("Run containers from the Catalog to stream live logs and monitor multiple runs concurrently."),
                            )
                            .into_any_element()
                    } else {
                        v_flex()
                            .id("jobs-list-scroll")
                            .flex_1()
                            .min_h_0()
                            .overflow_y_scrollbar()
                            .p_2()
                            .gap_1()
                            .children(self.jobs.iter().enumerate().map(|(ix, job)| {
                                let is_selected = selected_id.as_deref() == Some(job.id.as_str());
                                let jid = job.id.clone();

                                v_flex()
                                    .id(("job-item", ix))
                                    .w_full()
                                    .p_2p5()
                                    .gap_1()
                                    .rounded(cx.theme().radius)
                                    .border_1()
                                    .cursor_pointer()
                                    .when(is_selected, |this| {
                                        this.bg(cx.theme().list_active)
                                            .border_color(cx.theme().primary.opacity(0.6))
                                    })
                                    .when(!is_selected, |this| {
                                        this.border_color(gpui_kit::transparent_black())
                                            .hover(|s| s.bg(cx.theme().list_hover))
                                    })
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.selected_job_id = Some(jid.clone());
                                        cx.notify();
                                    }))
                                    .child(
                                        h_flex()
                                            .justify_between()
                                            .items_center()
                                            .gap_1p5()
                                            .child(
                                                h_flex()
                                                    .gap_1p5()
                                                    .items_center()
                                                    .min_w_0()
                                                    .when(job.status.is_running(), |this| {
                                                        this.child(Spinner::new().xsmall())
                                                    })
                                                    .child(
                                                        div()
                                                            .text_sm()
                                                            .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                                            .truncate()
                                                            .child(format!("{}:{}", job.image_name, job.tag)),
                                                    ),
                                            )
                                            .child(render_job_status_tag(&job.status)),
                                    )
                                    .child(
                                        h_flex()
                                            .justify_between()
                                            .text_xs()
                                            .text_color(cx.theme().muted_foreground)
                                            .child(job.started_utc.format("%H:%M:%S").to_string())
                                            .child(job.formatted_elapsed()),
                                    )
                            }))
                            .into_any_element()
                    }),
            )
            // Right: Live Log Viewer
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .overflow_hidden()
                    .child(if let Some(job) = selected_job {
                        let job_id_stop = job.id.clone();
                        let job_id_rerun = job.id.clone();
                        let logs_text = job.logs.join("\n");
                        let cmd_copy = job.display_command.clone();
                        let is_running = job.status.is_running();

                        v_flex()
                            .size_full()
                            .child(
                                h_flex()
                                    .px_5()
                                    .py_3()
                                    .justify_between()
                                    .items_center()
                                    .border_b_1()
                                    .border_color(cx.theme().border)
                                    .gap_3()
                                    .child(
                                        v_flex()
                                            .min_w_0()
                                            .gap_0p5()
                                            .child(
                                                h_flex()
                                                    .gap_2()
                                                    .items_center()
                                                    .child(
                                                        div()
                                                            .text_base()
                                                            .font_weight(gpui_kit::FontWeight::BOLD)
                                                            .child(format!("pegi3s/{}:{}", job.image_name, job.tag)),
                                                    )
                                                    .child(render_job_status_tag(&job.status))
                                                    .child(
                                                        Tag::secondary()
                                                            .outline()
                                                            .small()
                                                            .child(job.formatted_elapsed()),
                                                    ),
                                            )
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .text_color(cx.theme().muted_foreground)
                                                    .truncate()
                                                    .child(format!("Container: {}", job.container_name)),
                                            ),
                                    )
                                    .child(
                                        h_flex()
                                            .gap_1p5()
                                            .flex_shrink_0()
                                            .child(
                                                Button::new("job-copy-cmd")
                                                    .ghost()
                                                    .xsmall()
                                                    .icon(IconName::Copy)
                                                    .label("Copy Cmd")
                                                    .on_click(cx.listener(move |this, _, window, cx| {
                                                        this.copy_to_clipboard(
                                                            cmd_copy.clone(),
                                                            "Docker command",
                                                            window,
                                                            cx,
                                                        );
                                                    })),
                                            )
                                            .child(
                                                Button::new("job-copy-logs")
                                                    .outline()
                                                    .xsmall()
                                                    .icon(IconName::Copy)
                                                    .label("Copy Logs")
                                                    .on_click(cx.listener(move |this, _, window, cx| {
                                                        this.copy_to_clipboard(
                                                            logs_text.clone(),
                                                            "job logs",
                                                            window,
                                                            cx,
                                                        );
                                                    })),
                                            )
                                            .when(is_running, |this| {
                                                this.child(
                                                    Button::new("job-stop")
                                                        .danger()
                                                        .xsmall()
                                                        .icon(IconName::Square)
                                                        .label("Stop")
                                                        .on_click(cx.listener(move |this, _, _, cx| {
                                                            this.stop_job(&job_id_stop, cx);
                                                        })),
                                                )
                                            })
                                            .when(!is_running, |this| {
                                                this.child(
                                                    Button::new("job-rerun")
                                                        .primary()
                                                        .xsmall()
                                                        .icon(IconName::Play)
                                                        .label("Re-run")
                                                        .on_click(cx.listener(move |this, _, window, cx| {
                                                            this.rerun_job(&job_id_rerun, window, cx);
                                                        })),
                                                )
                                            }),
                                    ),
                            )
                            .child(
                                v_flex()
                                    .id("job-logs-scroll")
                                    .flex_1()
                                    .min_h_0()
                                    .overflow_y_scrollbar()
                                    .p_4()
                                    .bg(cx.theme().sidebar)
                                    .gap_0p5()
                                    .children(job.logs.iter().map(|line| {
                                        div()
                                            .text_xs()
                                            .text_color(if line.starts_with("ERROR:") {
                                                cx.theme().danger
                                            } else if line.starts_with("$ ") {
                                                cx.theme().primary
                                            } else {
                                                cx.theme().foreground
                                            })
                                            .child(if line.is_empty() {
                                                " ".to_string()
                                            } else {
                                                line.clone()
                                            })
                                    })),
                            )
                            .into_any_element()
                    } else {
                        v_flex()
                            .size_full()
                            .items_center()
                            .justify_center()
                            .text_color(cx.theme().muted_foreground)
                            .child("Select a job on the left to inspect its live output.")
                            .into_any_element()
                    }),
            )
    }

    /// Compact bottom drawer showing live output of the active job without leaving Catalog.
    pub fn render_job_drawer(
        &self,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let selected_job = self
            .selected_job_id
            .as_deref()
            .and_then(|id| self.jobs.iter().find(|j| j.id == id))
            .or_else(|| self.jobs.first());

        let Some(job) = selected_job else {
            return div().into_any_element();
        };

        let job_id_stop = job.id.clone();
        let is_running = job.status.is_running();
        let tail: Vec<String> = job.logs.iter().rev().take(40).rev().cloned().collect();

        v_flex()
            .h(px(210.))
            .w_full()
            .flex_shrink_0()
            .border_t_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().sidebar)
            .child(
                h_flex()
                    .px_3()
                    .py_1p5()
                    .justify_between()
                    .items_center()
                    .border_b_1()
                    .border_color(cx.theme().border)
                    .child(
                        h_flex()
                            .gap_2()
                            .items_center()
                            .when(is_running, |this| this.child(Spinner::new().xsmall()))
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                    .child(format!("pegi3s/{}:{}", job.image_name, job.tag)),
                            )
                            .child(render_job_status_tag(&job.status))
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground)
                                    .child(job.formatted_elapsed()),
                            ),
                    )
                    .child(
                        h_flex()
                            .gap_1()
                            .when(is_running, |this| {
                                this.child(
                                    Button::new("drawer-stop")
                                        .danger()
                                        .xsmall()
                                        .icon(IconName::Square)
                                        .label("Stop")
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.stop_job(&job_id_stop, cx);
                                        })),
                                )
                            })
                            .child(
                                Button::new("drawer-expand")
                                    .ghost()
                                    .xsmall()
                                    .icon(IconName::Maximize)
                                    .label("Open Jobs")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.page = AppPage::Jobs;
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new("drawer-close")
                                    .ghost()
                                    .xsmall()
                                    .icon(IconName::Close)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.show_job_drawer = false;
                                        cx.notify();
                                    })),
                            ),
                    ),
            )
            .child(
                v_flex()
                    .id("job-drawer-scroll")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scrollbar()
                    .px_3()
                    .py_2()
                    .gap_0p5()
                    .children(tail.into_iter().map(|line| {
                        div()
                            .text_xs()
                            .text_color(if line.starts_with("$ ") {
                                cx.theme().primary
                            } else {
                                cx.theme().foreground
                            })
                            .child(if line.is_empty() {
                                " ".to_string()
                            } else {
                                line
                            })
                    })),
            )
            .into_any_element()
    }
}

fn render_job_status_tag(status: &JobStatus) -> Tag {
    match status {
        JobStatus::Running => Tag::primary().small().child("Running"),
        JobStatus::Succeeded(_) => Tag::success().small().child("Completed"),
        JobStatus::Failed(code) => Tag::danger().small().child(format!("Exit {code}")),
        JobStatus::Cancelled => Tag::warning().small().child("Cancelled"),
        JobStatus::Error(_) => Tag::danger().small().child("Error"),
    }
}
