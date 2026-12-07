// Kindling's pages work without this script. With it, ticking a step or a
// date saves in place instead of reloading the page, and a stage picked
// from the menu moves at once.

document.addEventListener("submit", async (event) => {
  const form = event.target;
  if (!form.classList.contains("toggle")) return;
  event.preventDefault();
  const button = form.querySelector("button");
  button.disabled = true;
  try {
    const res = await fetch(form.action, { method: "POST", redirect: "manual" });
    if (res.type !== "opaqueredirect" && !res.ok) throw new Error(String(res.status));
    const done = !button.classList.contains("done");
    button.classList.toggle("done", done);
    button.setAttribute("aria-pressed", String(done));
    const row = form.closest("li");
    row?.querySelector(".task-text")?.classList.toggle("done", done);
    if (row?.querySelector(".deadline-text")) row.classList.toggle("done", done);
  } catch {
    // Fall back to a plain submit, which reloads the page.
    form.submit();
  } finally {
    button.disabled = false;
  }
});

document.addEventListener("change", (event) => {
  const el = event.target;
  if (el.matches("select[data-autosubmit]")) el.form?.requestSubmit();
});
