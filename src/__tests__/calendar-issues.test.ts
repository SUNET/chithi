import { describe, expect, it, vi } from "vitest";
import { mount } from "@vue/test-utils";
import { createPinia } from "pinia";
import { nextTick } from "vue";
import { createMemoryHistory, createRouter } from "vue-router";
import CalendarIssues from "@/components/calendar/CalendarIssues.vue";
import * as api from "@/lib/tauri";
import { useAccountsStore } from "@/stores/accounts";
import { useCalendarStore } from "@/stores/calendar";

vi.mock("@/lib/tauri", () => ({
  getEvents: vi.fn(),
  listCalendarOccurrences: vi.fn(),
  syncCalendars: vi.fn(),
}));

const handlers = new Map<string, (event: { payload: unknown }) => void>();
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn((name: string, handler: (event: { payload: unknown }) => void) => {
    handlers.set(name, handler);
    return Promise.resolve(() => handlers.delete(name));
  }),
}));

function emit(name: string, payload: unknown) {
  handlers.get(name)!({ payload });
  return nextTick();
}

async function mountIssues(mobile = false) {
  const pinia = createPinia();
  const router = createRouter({
    history: createMemoryHistory(),
    routes: [
      { path: "/calendar", name: "calendar", component: {} },
      { path: "/settings", name: "settings", component: {} },
    ],
  });
  await router.push("/calendar");
  useAccountsStore(pinia).accounts = [{
    id: "work", display_name: "Work", email: "work@example.test", username: "work",
    provider: "generic", mail_protocol: "imap", enabled: true,
    mail_sync_interval_seconds: null, calendar_sync_interval_seconds: null,
    contacts_sync_interval_seconds: null, has_calendar_binding: true,
    has_contacts_binding: false, meet_protocol: "",
  }];
  const calendar = useCalendarStore(pinia);
  const wrapper = mount(CalendarIssues, { props: { mobile }, global: {
    plugins: [pinia, router],
    stubs: { teleport: true },
  } });
  return { wrapper, calendar, router };
}

describe("Calendar issues", () => {
  it.each([false, true])("shows refresh progress and keeps notice actions in the popup (mobile=%s)", async (mobile) => {
    const { wrapper, calendar } = await mountIssues(mobile);
    const retry = vi.spyOn(calendar, "retryNavigation").mockResolvedValue();
    const verify = vi.spyOn(calendar, "repairIncompleteOccurrences").mockResolvedValue();
    const acknowledge = vi.spyOn(calendar, "acknowledgeArchivedGraphCalendars").mockResolvedValue();
    calendar.loading = true;
    await nextTick();
    expect(wrapper.get('[role="status"]').text()).toBe("Refreshing calendar…");
    expect(wrapper.find("section").exists()).toBe(false);

    vi.mocked(api.getEvents).mockRejectedValueOnce(new Error("Read failed"));
    await expect(calendar.fetchEvents()).rejects.toThrow("Read failed");
    calendar.unverifiedSeriesIds = ["series"];
    calendar.unresolvedOccurrences = [{ event_id: "child", calendar_id: "calendar", account_id: "work" }];
    calendar.archivedGraphCalendars = [{
      id: "archived", account_id: "work", name: "Calendar",
      retained_event_count: 245, replay_address_count: 3, acknowledged: false,
    }];
    await nextTick();
    expect(wrapper.find('[role="status"]').exists()).toBe(false);
    await wrapper.get('button[aria-label="Calendar issues"]').trigger("click");
    const popup = wrapper.get("section");
    expect(popup.text()).toContain("Could not load calendar dates");
    expect(popup.text()).toContain("1 recurring series need a provider refresh");
    expect(popup.text()).toContain("Some recurring dates may be incomplete until verified");
    const archiveNotice = popup.get(".archived-graph-notice");
    expect(archiveNotice.text()).toContain("245 cached event(s)");
    for (const [label, action] of [
      ["Retry", retry],
      ["Verify with provider", verify],
      ["Acknowledge", acknowledge],
    ] as const) {
      await popup.findAll("button").find((button) => button.text() === label)!.trigger("click");
      expect(action).toHaveBeenCalledOnce();
    }
    wrapper.unmount();
  });

  it.each([false, true])("shows sync and display details on demand (mobile=%s)", async (mobile) => {
    const { wrapper, calendar } = await mountIssues(mobile);
    const errors = Array.from({ length: 40 }, (_, index) => `Remote resource ${index} could not be displayed`);
    calendar.displayErrors = errors;
    await emit("calendar-sync-error", {
      account_id: "work", error: "Query changed before snapshot completion", auth_required: false,
    });

    expect(wrapper.find("section").exists()).toBe(false);
    await wrapper.get("button[aria-label='Calendar issues']").trigger("click");
    const details = wrapper.findAll("li").map((item) => item.text());
    expect(details).toEqual(["Work: Query changed before snapshot completion", ...errors]);

    calendar.displayErrors = [];
    await emit("calendar-sync-complete", "work");
    expect(wrapper.find("section").exists()).toBe(false);
    expect(wrapper.find("button").exists()).toBe(false);
    wrapper.unmount();
  });

  it("prompts for sign-in once per failure, keeps the indicator, and links to Settings", async () => {
    const { wrapper, router } = await mountIssues();
    const failure = { account_id: "work", error: "Sign-in expired", auth_required: true };
    await emit("calendar-sync-error", failure);
    expect(wrapper.get("[role=alert]").text()).toContain("resume syncing Work");
    expect(wrapper.get("section a").attributes("href")).toBe("/settings");
    await wrapper.get("section button").trigger("click");

    await emit("calendar-sync-error", failure);
    expect(wrapper.find("section").exists()).toBe(false);
    const indicator = "button[aria-label='Calendar issues: sign-in expired']";
    await wrapper.get(indicator).trigger("click");
    expect(wrapper.get("section").text()).toContain("Sign-in expired");

    await emit("calendar-sync-complete", "work");
    expect(wrapper.find(indicator).exists()).toBe(false);
    await emit("calendar-sync-error", failure);
    expect(wrapper.get("[role=alert]").text()).toContain("resume syncing Work");
    await wrapper.get("section a").trigger("click");
    await router.isReady();
    await vi.waitFor(() => expect(router.currentRoute.value.name).toBe("settings"));
    expect(wrapper.find("section").exists()).toBe(false);
    wrapper.unmount();
  });

  it("clears sign-in notices immediately and keeps unrelated calendar errors", async () => {
    const { wrapper, calendar } = await mountIssues();
    let rejectSync!: (reason: Error) => void;
    vi.mocked(api.syncCalendars).mockReturnValueOnce(new Promise((_, reject) => {
      rejectSync = reject;
    }));
    const sync = calendar.syncCalendars("work");
    const expired = new Error("Old sign-in expired");
    await emit("calendar-sync-error", {
      account_id: "work", error: expired.message, auth_required: true,
    });
    expect(wrapper.get("[role=alert]").text()).toContain("Calendar sign-in expired");
    await emit("calendar-sync-error", {
      account_id: "work", error: "Snapshot changed", auth_required: false,
    });
    await emit("account-signed-in", "work");
    rejectSync(expired);
    await expect(sync).rejects.toBe(expired);
    expect(wrapper.find("section").exists()).toBe(false);
    await wrapper.get("button[aria-label='Calendar issues']").trigger("click");
    expect(wrapper.get("section").text()).toContain("Snapshot changed");
    expect(wrapper.get("section").text()).not.toContain(expired.message);
    wrapper.unmount();
  });
});
