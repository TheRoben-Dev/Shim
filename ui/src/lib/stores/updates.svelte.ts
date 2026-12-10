/**
 * Test-build updates: checks GitHub Releases shortly after start and every
 * 30 minutes. With automatic updates on, a new build is downloaded and
 * swapped in right away; the banner then only asks for a restart.
 */
import { api, errorText, type UpdateStatus } from "../api";
import { settings } from "./settings.svelte";

const FIRST_CHECK_MS = 4_000;
const EVERY_MS = 30 * 60_000;

class UpdatesStore {
  status = $state<UpdateStatus | null>(null);
  /** A version swapped in on disk; runs after restart. */
  installed = $state<string | null>(null);
  busy = $state(false);
  error = $state<string | null>(null);
  dismissed = $state(false);
  checkedAt = $state<Date | null>(null);

  #timer: ReturnType<typeof setInterval> | undefined;

  start() {
    setTimeout(() => void this.check(), FIRST_CHECK_MS);
    this.#timer = setInterval(() => void this.check(), EVERY_MS);
    return () => clearInterval(this.#timer);
  }

  async check() {
    if (this.busy) return;
    this.busy = true;
    try {
      this.status = await api.updateCheck();
      this.error = null;
      this.checkedAt = new Date();
    } catch (e) {
      this.error = errorText(e);
    } finally {
      this.busy = false;
    }
    if (this.status?.kind === "available" && settings.value.autoUpdate) await this.install();
  }

  async install() {
    if (this.busy) return;
    this.busy = true;
    try {
      const r = await api.updateInstall();
      if (r.kind === "installed") {
        this.installed = r.version;
        this.dismissed = false;
      }
      this.error = null;
    } catch (e) {
      this.error = errorText(e);
    } finally {
      this.busy = false;
    }
  }

  async restart() {
    try {
      await api.updateRestart();
    } catch (e) {
      this.error = errorText(e);
    }
  }
}

export const updates = new UpdatesStore();
