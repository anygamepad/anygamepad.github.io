// The test mode (roadmap task H4, ADR 0008): the list of controllers (the
// lab's units and the catalog's models), the ways to connect a picked one,
// automatic detection of a pad connected without picking, and a session that
// runs a test plan on the pad with the library's test runner (WebAssembly),
// ending with an anonymous test report saved in this browser and downloaded.
//
// The tester (tester.ts) owns the devices and the frame loop: it tells the
// test mode about pads that come and go, and calls `frame()` once a frame.
// Logic lives here; App.html only renders `view.test`.
//
// Identification is meant to be transparent to the person: the WebHID
// identity of a pad (its USB IDs) wins over its Gamepad API twin's, pads
// granted to WebHID before are detected without a click, a PlayStation
// pad's firmware is read by itself when that changes nothing for the pad,
// and when detection leaves no doubt the plans follow without a "Confirm"
// step.
//
// The runner, catalog and plans are a WebAssembly module of their own (W9),
// loaded when the tab first opens (`loadTesting()`). The tester's module
// describes each pad (`testDevice()`), gives what it read once a frame
// (`testInput()`) and sends the outputs the session asks for (`send()`).

import type {
  Environment,
  Gamepads,
  GamepadState,
  HidDevices,
  OutputCommand,
  ReportForm,
  Transport,
} from "./wasm/anygamepad_wasm.js";
import type {
  Axis,
  Button,
  CatalogModel,
  ChoiceResult,
  DetectedCandidate,
  Detection,
  GamepadState as TestState,
  PlanInfo,
  TestDevice,
  TestSelection,
  TestSession,
  TestStatus,
} from "./wasm-testing/anygamepad_wasm_testing.js";
import { ControllerDrawing } from "./drawing";
import { layoutFor } from "./layouts";
import { deleteTestReport, listTestReports, saveTestReport, type StoredTestReport } from "./storage";

/** The test mode's WebAssembly module. */
export type TestingModule = typeof import("./wasm-testing/anygamepad_wasm_testing.js");

/** Loads and starts the test mode's module (once; later calls share it). */
let loading: Promise<TestingModule> | undefined;
export const loadTesting = (): Promise<TestingModule> => {
  loading ??= import("./wasm-testing/anygamepad_wasm_testing.js").then(async (module) => {
    await module.default();
    return module;
  });
  return loading;
};

/** A connected pad, as the tester gives it. */
export interface TestPad {
  /** `gamepad:<id>` or `webhid:<id>`. */
  key: string;
  source: "gamepad" | "webhid";
  id: number;
  name: string;
  /** Whether it can be read now (WebHID devices open asynchronously). */
  open: boolean;
  /** Its canonical state at the last frame, when known. */
  state: GamepadState | undefined;
  /** A decoded WebHID pad's report form at the last frame (USB, or
   * Bluetooth's reduced or full report), once a report decoded. */
  form: ReportForm | undefined;
}

/** What the test mode needs from the tester. */
export interface TestHost {
  gamepads(): Gamepads | undefined;
  hids(): HidDevices | undefined;
  environment(): Environment | null;
  /** The pads the page lists (a decoded WebHID pad hides its Gamepad API twin). */
  pads(): TestPad[];
  /** Sends a saved test report to the database, when the person turned
   * sending on: whether it was sent; rejects when sending failed. */
  sendTestReport(report: unknown): Promise<boolean>;
}

type Stage = "loading" | "list" | "connect" | "waiting" | "check" | "detected" | "plan" | "running" | "summary";

export interface UnitRow {
  code: string;
  model: string;
  title: string;
  notes: string;
}

export interface ModelRow {
  id: string;
  title: string;
  generic: boolean;
  units: string;
  candidate: boolean;
}

export interface ConnectionCard {
  key: string;
  mode: string;
  modeName: string;
  transport: Transport;
  transportName: string;
  modeHowTo: string;
  howTo: string;
  known: boolean;
  tested: boolean;
}

export interface CandidateRow {
  index: number;
  title: string;
}

export interface ResultRow {
  step: string;
  status: string;
  detail: string;
}

export interface ReviewRow {
  field: string;
  text: string;
  flagged: boolean;
}

/** A test report saved in this browser, in the history. */
export interface HistoryRow {
  id: number;
  /** When it was saved, in the person's locale. */
  date: string;
  title: string;
  /** Unit, plan and environment. */
  facts: string;
  summary: string;
  failed: boolean;
}

/** The firmware check of a PlayStation pad connected through WebHID. */
export interface FirmwareView {
  /** `pending` until the pad's reports tell whether reading changes
   * anything: read by itself if not, else offered (`offer`). */
  state: "pending" | "offer" | "reading" | "answered" | "silent";
  /** Reading switches a Bluetooth pad to its full report. */
  bluetooth: boolean;
  /** What it answered. */
  text: string;
}

export interface TestView {
  stage: Stage;
  search: string;
  units: UnitRow[];
  models: ModelRow[];
  /** The model picked or detected. */
  model: { id: string; title: string; notes: string } | null;
  cards: ConnectionCard[];
  /** What the session will test, once known. */
  choice: { title: string; transportKnown: boolean } | null;
  /** Detection's candidates, most likely first, and the one shown. */
  candidates: CandidateRow[];
  candidate: number;
  /** Transports the person picks from when the API does not tell. */
  transports: { transport: Transport; name: string }[];
  /** Units of the model this browser knows (the inventory's, the saved
   * reports'), the one picked last first. */
  unitOptions: string[];
  /** The unit's code; `null` for none. */
  unit: string | null;
  /** The code a new unit of the model would get (`DS5-03`, F4). */
  unitProposal: string;
  /** Why the code typed cannot be one. */
  unitError: string | null;
  padName: string;
  check: string | null;
  plans: PlanInfo[];
  status: TestStatus | null;
  /** The prompt as `kind[:detail]` (`press:south`, `ask:rumble`), for tests. */
  promptKey: string;
  progress: number;
  results: ResultRow[];
  summary: string;
  review: ReviewRow[];
  fileName: string;
  notes: string;
  saved: string | null;
  error: string | null;
  /** The test reports saved in this browser, newest first. */
  history: HistoryRow[];
  /** The detected pad's API hides its USB IDs (macOS's GameController
   * path): WebHID can tell the exact model. */
  idsHidden: boolean;
  /** The firmware check, for a PlayStation pad read through WebHID. */
  firmware: FirmwareView | null;
  /** A note on the prompt for this environment (macOS takes Home). */
  promptNote: string;
  /** The plans followed detection with nothing to confirm: the plan stage
   * shows the unit and a way back to the detected stage. */
  autoConfirmed: boolean;
}

export const emptyTestView = (): TestView => ({
  stage: "loading",
  search: "",
  units: [],
  models: [],
  model: null,
  cards: [],
  choice: null,
  candidates: [],
  candidate: 0,
  transports: [],
  unitOptions: [],
  unitProposal: "",
  unitError: null,
  unit: null,
  padName: "",
  check: null,
  plans: [],
  status: null,
  promptKey: "",
  progress: 0,
  results: [],
  summary: "",
  review: [],
  fileName: "",
  notes: "",
  saved: null,
  error: null,
  history: [],
  idsHidden: false,
  firmware: null,
  promptNote: "",
  autoConfirmed: false,
});

const TRANSPORT_NAMES: Record<Transport, string> = {
  unknown: "Unknown",
  usb: "USB cable",
  bluetooth: "Bluetooth",
  bluetooth_le: "Bluetooth LE",
  dongle: "Wireless receiver",
};

const STATUS_NAMES: Record<string, string> = {
  pass: "Pass",
  fail: "Fail",
  skipped: "Skipped",
  not_applicable: "Not applicable",
  error: "Error",
};

/** The controls a prompt asks for, to mark on the drawing. */
const promptTargets = (status: TestStatus | null): (Button | Axis)[] => {
  const prompt = status?.prompt;
  switch (prompt?.kind) {
    case "press":
      return [prompt.button];
    case "circle":
      return [prompt.side === "right" ? "right_stick_x" : "left_stick_x"];
    case "pull":
      return [prompt.side === "right" ? "right_trigger" : "left_trigger"];
    default:
      return [];
  }
};

const OS_NAMES: Record<string, string> = { linux: "Linux", windows: "Windows", macos: "macOS", android: "Android", ios: "iOS" };
const BROWSER_NAMES: Record<string, string> = { blink: "Chromium", gecko: "Firefox", webkit: "Safari" };
const API_NAMES: Record<string, string> = { gamepad_api: "Gamepad API", webhid: "WebHID" };

/** A prompt as `kind[:detail]`, for the page's tests. */
const promptKey = (status: TestStatus): string => {
  const prompt = status.prompt;
  switch (prompt.kind) {
    case "press":
      return `press:${prompt.button}`;
    case "circle":
    case "pull":
      return `${prompt.kind}:${prompt.side}`;
    case "watch":
    case "ask":
      return `${prompt.kind}:${prompt.output}`;
    default:
      return prompt.kind;
  }
};

/** A model's title: its vendor and name, the vendor once (`Nintendo Switch Pro Controller`). */
const titleOf = (model: CatalogModel): string =>
  model.name.startsWith(model.vendor) ? model.name : `${model.vendor} ${model.name}`;

/** How long a Bluetooth pad may take to send a report that tells its form
 * before the firmware check is offered instead of read. */
const FIRMWARE_WAIT_MS = 2000;

/** Two pads pressed this close together are one pad seen twice (its Gamepad
 * API and WebHID twins). */
const TWIN_PRESS_MS = 100;

/** Whether two product names are the same name. */
const sameName = (a: string | undefined, b: string | undefined): boolean =>
  !!a && !!b && a.trim().toLowerCase() === b.trim().toLowerCase();

/** Whether two selections test the same configuration (the unit aside). */
const sameChoice = (a: TestSelection, b: TestSelection): boolean =>
  a.model === b.model && a.mode === b.mode && a.transport === b.transport;

/** localStorage key of the unit picked last for a model, on this machine. */
const lastUnitKey = (model: string): string => `anygamepad.test.last-unit.${model}`;

const readLastUnit = (model: string): string | null => {
  try {
    return localStorage.getItem(lastUnitKey(model));
  } catch {
    return null;
  }
};

/** The configuration a session will test. */
interface Plan {
  start: "list" | "connecting";
  confirmed: TestSelection;
  detected: TestSelection | undefined;
}

export class TestMode {
  private readonly models: CatalogModel[];
  private readonly unitList: UnitRow[];
  private reports: StoredTestReport[] = [];
  /** The pad the next session runs on. */
  private padKey: string | null = null;
  /** Detection of that pad, when it ran. */
  private detection: Detection | undefined;
  /** The mode and transport picked from the cards. */
  private picked: { mode: string; transport: Transport } | null = null;
  private plan: Plan | null = null;
  private session: TestSession | undefined;
  private sessionPad: { key: string; source: "gamepad" | "webhid"; id: number } | null = null;
  private planId = "";
  /** The file name this session's report was saved under, if it was. */
  private savedName: string | null = null;
  private lastStep = -1;
  /** Whether each pad had a button pressed at the last frame. */
  private readonly pressed = new Map<string, boolean>();
  /** When each pad's last press began (`performance.now()`). */
  private readonly pressedAt = new Map<string, number>();
  /** In the detected stage: answers from the pad count once it was released. */
  private armed = false;
  /** WebHID pads the test mode has looked at. */
  private readonly seen = new Set<string>();
  /** WebHID pads to offer to the stage once open, each with whether it
   * arrived while the page watched (connected now) or was there already
   * (granted before, reopened by the browser, or connected on another
   * tab). */
  private readonly pending = new Map<string, boolean>();
  /** When the firmware check of the detected pad started waiting for a
   * report that tells its form. */
  private firmwareSince = 0;
  /** The person went back from plans that followed detection: this
   * detection keeps its "Confirm" step. */
  private held = false;
  /** The pad's drawing in the detected and running stages. */
  private drawing: { key: string; drawing: ControllerDrawing; targets: string } | undefined;
  /** The state the drawing shows for the pad under test (read by `feed`). */
  private sessionState: TestState | undefined;

  constructor(
    private readonly testing: TestingModule,
    private readonly host: TestHost,
    private readonly view: TestView,
  ) {
    this.models = testing.catalogModels();
    const names = new Map(this.models.map((model) => [model.id, titleOf(model)]));
    this.unitList = testing.labUnits().map((unit) => ({
      code: unit.code,
      model: unit.model,
      title: `${unit.code} · ${names.get(unit.model) ?? unit.model}`,
      notes: unit.notes ?? "",
    }));
    view.plans = testing.testPlans();
    view.units = this.unitList;
    this.filter();
    view.stage = "list";
    listTestReports()
      .then((reports) => {
        this.reports = reports;
        this.refreshCards();
        this.refreshHistory();
      })
      .catch(() => {
        // Storage unavailable: nothing shows as tested.
      });
  }

  /** Whether a session runs. */
  busy(): boolean {
    return this.session !== undefined;
  }

  /** Whether the test mode reads this pad itself (its session's pad). */
  owns(key: string): boolean {
    return this.session !== undefined && this.sessionPad?.key === key;
  }

  // Actions of App.html.

  readonly search = (text: string): void => {
    this.view.search = text;
    this.filter();
  };

  readonly pickModel = (id: string, unit?: string): void => {
    const model = this.model(id);
    if (!model) return;
    this.view.model = { id, title: titleOf(model), notes: model.notes ?? "" };
    this.offerUnits(id, unit);
    this.picked = null;
    this.view.error = null;
    this.refreshCards();
    this.view.stage = "connect";
  };

  readonly pickCard = (key: string): void => {
    const card = this.view.cards.find((c) => c.key === key);
    const model = this.view.model;
    if (!card || !model || this.view.unitError) return;
    this.picked = { mode: card.mode, transport: card.transport };
    // Picked after "Choose another": the pad is already connected.
    if (this.padKey && this.detection) {
      this.plan = {
        start: "connecting",
        confirmed: this.selection(model.id, card.mode, card.transport, this.view.unit),
        detected: this.best(this.detection),
      };
      this.toPlan();
      return;
    }
    this.view.choice = { title: `${model.title} · ${card.modeName} · ${card.transportName}`, transportKnown: true };
    this.view.stage = "waiting";
    // A pad already connected answers the prompt by a press.
  };

  readonly back = (): void => {
    this.reset();
  };

  readonly backToCards = (): void => {
    if (this.view.model) this.pickModel(this.view.model.id, this.view.unit ?? undefined);
  };

  readonly goOn = (): void => {
    if (this.plan) this.toPlan();
  };

  readonly pickCandidate = (index: number): void => {
    if (!this.detection?.candidates[index]) return;
    this.view.candidate = index;
    this.showCandidate(this.detection.candidates[index]);
  };

  readonly setTransport = (transport: Transport): void => {
    const candidate = this.detection?.candidates[this.view.candidate];
    if (!candidate) return;
    candidate.transport = transport;
    this.showCandidate(candidate);
  };

  readonly setUnit = (code: string): void => {
    const trimmed = code.trim();
    this.view.unit = trimmed === "" ? null : trimmed;
    this.view.unitError =
      trimmed === "" || this.testing.isUnitCode(trimmed)
        ? null
        : "A code is 1 to 16 letters, digits and hyphens (DS5-03), never a name.";
  };

  /** Names the pad as a new unit, with the proposed code. */
  readonly newUnit = (): void => {
    this.setUnit(this.view.unitProposal);
  };

  readonly confirm = (): void => {
    const candidate = this.detection?.candidates[this.view.candidate];
    if (this.view.stage !== "detected" || !candidate || candidate.transport === undefined) return;
    if (this.view.unitError) return;
    const confirmed = this.selection(candidate.model, candidate.mode, candidate.transport, this.view.unit);
    this.plan = { start: "connecting", confirmed, detected: this.best(this.detection) };
    this.toPlan();
  };

  readonly chooseAnother = (): void => {
    if (this.view.stage !== "detected") return;
    this.view.stage = "list";
    this.filter();
  };

  /** From plans that followed detection: back to what was detected, to
   * pick another candidate or say how it is connected. */
  readonly review = (): void => {
    if (this.view.stage !== "plan" || !this.view.autoConfirmed) return;
    this.held = true;
    this.plan = null;
    this.armed = false;
    this.view.autoConfirmed = false;
    this.view.stage = "detected";
  };

  readonly start = (planId: string): void => {
    const pad = this.host.pads().find((p) => p.key === this.padKey);
    const plan = this.plan;
    if (!pad || !plan) {
      this.view.error = "The pad is not connected any more.";
      return;
    }
    // Plans that followed detection show the unit with them.
    if (this.view.autoConfirmed) {
      if (this.view.unitError) return;
      plan.confirmed.unit = this.view.unit ?? undefined;
    }
    const setup = {
      plan: planId,
      start: plan.start,
      confirmed: plan.confirmed,
      detected: plan.detected,
    };
    try {
      const device = this.testDevice(pad);
      if (device) this.session = this.testing.startTest(device, setup);
    } catch (error) {
      this.view.error = `Cannot test this pad here (${String(error)}).`;
      return;
    }
    if (!this.session) return;
    if (plan.confirmed.unit) {
      try {
        localStorage.setItem(lastUnitKey(plan.confirmed.model), plan.confirmed.unit);
      } catch {
        // Private windows may refuse: the unit is asked again next time.
      }
    }
    this.sessionPad = { key: pad.key, source: pad.source, id: pad.id };
    this.planId = planId;
    this.savedName = null;
    this.lastStep = -1;
    this.view.results = [];
    this.view.notes = "";
    this.view.saved = null;
    this.view.error = null;
    this.view.stage = "running";
  };

  readonly answer = (answer: "yes" | "no" | "not_sure"): void => {
    this.session?.answer(answer, performance.now());
  };

  readonly skip = (): void => {
    this.session?.skip(performance.now());
  };

  readonly notOnThisPad = (): void => {
    this.session?.notOnThisPad(performance.now());
  };

  readonly nothingHappens = (): void => {
    this.session?.nothingHappens(performance.now());
  };

  readonly repeat = (): void => {
    this.session?.repeat(performance.now());
  };

  /** Ends the session early: the report holds the steps that ended. */
  readonly stop = (): void => {
    if (this.view.stage === "running") this.finish();
  };

  readonly setNotes = (text: string): void => {
    this.view.notes = text;
    this.session?.setNotes(text);
    this.outcome();
  };

  readonly save = async (): Promise<void> => {
    const outcome = this.outcome();
    const plan = this.plan;
    if (!outcome || !plan) return;
    const report = outcome.report as {
      device?: { host?: { os?: string; browser?: { engine?: string } }; views?: { identity?: { backend?: string } }[] };
    };
    let note: string;
    try {
      const saved = await saveTestReport({
        report: JSON.stringify(outcome.report),
        fileName: outcome.file_name,
        savedAt: Date.now(),
        model: plan.confirmed.model,
        mode: plan.confirmed.mode,
        transport: plan.confirmed.transport,
        unit: plan.confirmed.unit ?? null,
        os: report.device?.host?.os ?? "unknown",
        browser: report.device?.host?.browser?.engine ?? "unknown",
        api: report.device?.views?.[0]?.identity?.backend ?? "unknown",
        plan: this.planId,
        pass: outcome.summary.pass,
        fail: outcome.summary.fail,
      });
      this.reports.unshift(saved);
      this.refreshHistory();
      this.savedName = saved.fileName;
      note = `Saved in this browser as ${saved.fileName}.`;
    } catch (error) {
      note = `This browser did not save the report (${String(error)}): download it instead.`;
    }
    this.view.saved = note;
    // With the person's consent (the settings): the same report, sent.
    try {
      if (await this.host.sendTestReport(outcome.report)) note += " Sent to the anygamepad database.";
    } catch (error) {
      note += ` Not sent to the anygamepad database (${String(error)}): save it again to try again.`;
    }
    this.view.saved = note;
  };

  readonly download = (): void => {
    const outcome = this.outcome();
    if (!outcome) return;
    const blob = new Blob([`${JSON.stringify(outcome.report, null, 2)}\n`], { type: "application/json" });
    const link = document.createElement("a");
    link.href = URL.createObjectURL(blob);
    link.download = outcome.file_name;
    link.click();
    window.setTimeout(() => URL.revokeObjectURL(link.href), 1000);
  };

  /** Downloads a saved test report of the history. */
  readonly downloadSaved = (id: number): void => {
    const saved = this.reports.find((report) => report.id === id);
    if (!saved) return;
    let text = saved.report;
    try {
      text = JSON.stringify(JSON.parse(saved.report), null, 2);
    } catch {
      // Saved as written: download it as it is.
    }
    const blob = new Blob([`${text}\n`], { type: "application/json" });
    const link = document.createElement("a");
    link.href = URL.createObjectURL(blob);
    link.download = saved.fileName;
    link.click();
    window.setTimeout(() => URL.revokeObjectURL(link.href), 1000);
  };

  /** Deletes a saved test report of the history, after asking. */
  readonly deleteSaved = (id: number): void => {
    const saved = this.reports.find((report) => report.id === id);
    if (!saved || !window.confirm(`Delete ${saved.fileName} from this browser?`)) return;
    deleteTestReport(id)
      .then(() => {
        this.reports = this.reports.filter((report) => report.id !== id);
        this.refreshHistory();
        this.refreshCards();
      })
      .catch((error: unknown) => {
        this.view.error = `This browser did not delete it (${String(error)}).`;
      });
  };

  /** Reads the firmware information of the detected WebHID PlayStation pad,
   * after asking (the offer): Sony's pads answer it, many compatible pads do
   * not. A Bluetooth pad in its reduced report is switched to its full
   * report first, with its motion calibration, which the touchpad, motion
   * and battery steps need anyway. */
  readonly checkFirmware = (): void => {
    const firmware = this.view.firmware;
    const pad = this.host.pads().find((p) => p.key === this.padKey);
    const hids = this.host.hids();
    if (!firmware || firmware.state === "reading" || pad?.source !== "webhid" || !hids) return;
    const switched =
      firmware.bluetooth && pad.form !== "bluetooth_full"
        ? (hids.switchToFullReports(pad.id) as Promise<unknown>)
        : undefined;
    this.readFirmware(switched);
  };

  /** After a session: the same model's ways to connect, to test the next. */
  readonly next = (): void => {
    const model = this.view.model?.id;
    const unit = this.view.unit;
    this.endSession();
    this.reset();
    if (model) this.pickModel(model, unit ?? undefined);
  };

  // From the tester.

  /** A pad connected. */
  added(pad: TestPad, now: number): void {
    if (this.session && this.sessionPad === null) {
      this.reconnected(pad, now);
      return;
    }
    // A WebHID pad opens asynchronously, and its identity tells more than a
    // Gamepad API pad's: it is offered to the stage once open.
    if (pad.source === "webhid") {
      this.seen.add(pad.key);
      this.pending.set(pad.key, true);
      return;
    }
    this.answeredBy(pad);
  }

  /** A pad went away. */
  removed(key: string, now: number): void {
    this.pressed.delete(key);
    this.pressedAt.delete(key);
    this.seen.delete(key);
    this.pending.delete(key);
    if (this.session && this.sessionPad?.key === key) {
      this.session.removed(now);
      this.sessionPad = null;
      return;
    }
    if (this.padKey === key && this.view.stage !== "running" && this.view.stage !== "summary") {
      this.reset();
      this.view.error = "The pad went away.";
    }
  }

  /** Once a frame. */
  frame(now: number): void {
    if (this.session && this.view.stage === "running") {
      this.feed(now);
      this.draw();
      return;
    }
    this.look();
    this.upgradeToHid();
    this.autoFirmware(now);
    this.draw();
    // Presses first, then answers: a pad seen twice (its Gamepad API and
    // WebHID twins) shows one press on both, and its WebHID twin answers.
    const pressed: TestPad[] = [];
    for (const pad of this.host.pads()) {
      const down = (pad.state?.buttons.length ?? 0) > 0;
      const was = this.pressed.get(pad.key) ?? true;
      this.pressed.set(pad.key, down);
      if (!down && this.view.stage === "detected" && pad.key === this.padKey) this.armed = true;
      if (down && !was) {
        this.pressedAt.set(pad.key, now);
        pressed.push(pad);
      }
    }
    for (const pad of pressed) {
      if (this.view.stage === "detected" && pad.key === this.padKey) {
        if (!this.armed) continue;
        if (pad.state?.buttons.includes("south")) this.confirm();
        else if (pad.state?.buttons.includes("east")) this.chooseAnother();
        continue;
      }
      this.answeredBy(pad);
    }
  }

  // Internals.

  /** A pad connected or pressed while the page waits for one. A Gamepad
   * API pad answers through its WebHID twin when it has one open. */
  private answeredBy(pad: TestPad): void {
    const stage = this.view.stage;
    if (stage !== "waiting" && (stage !== "list" || this.padKey)) return;
    const twin = pad.source === "gamepad" ? this.hidTwinOf(pad.key) : undefined;
    const answer = (candidate: TestPad): boolean =>
      stage === "waiting" ? this.checkPad(candidate) : this.detect(candidate);
    if (!(twin && answer(twin))) answer(pad);
  }

  /** WebHID pads the test mode has not looked at yet: granted before and
   * reopened by the browser, or connected on another tab. */
  private look(): void {
    for (const pad of this.host.pads()) {
      if (pad.source !== "webhid" || this.seen.has(pad.key)) continue;
      this.seen.add(pad.key);
      this.pending.set(pad.key, false);
    }
  }

  /** Offers the WebHID pads that opened to the stage, before a session. */
  private upgradeToHid(): void {
    const stage = this.view.stage;
    if (stage === "loading" || stage === "running" || stage === "summary") {
      // What connects during a session is not offered after it.
      this.pending.clear();
      return;
    }
    for (const [key, arrived] of [...this.pending]) {
      const pad = this.host.pads().find((p) => p.key === key);
      if (!pad) {
        this.pending.delete(key);
        continue;
      }
      if (!pad.open) continue;
      this.pending.delete(key);
      this.offer(pad, arrived);
    }
  }

  /** An open WebHID pad, offered to the stage: the best identity wins. */
  private offer(pad: TestPad, arrived: boolean): void {
    const stage = this.view.stage;
    const current = this.padKey;
    if (!current) {
      // Nothing detected yet: it is detected, granted before or connected
      // now. A pad picked from the cards waits for one connected now.
      if (stage === "list") this.detect(pad);
      else if (stage === "waiting" && arrived) this.checkPad(pad);
      return;
    }
    if (current === pad.key) return;
    if (!(current.startsWith("gamepad:") && this.isTwin(pad, current))) {
      // Another pad, connected now while one is detected: the person means it.
      if (arrived && stage === "detected") this.detect(pad);
      return;
    }
    // The twin of the pad in hand: the same pad, better told.
    switch (stage) {
      case "detected":
        this.detect(pad);
        return;
      case "check":
        this.checkPad(pad);
        return;
      case "plan":
        this.replan(pad);
        return;
      default:
        // In the list after "Choose another", or its cards: the twin is
        // the pad from now on.
        this.padKey = pad.key;
        this.detection = this.identify(pad) ?? this.detection;
        this.view.padName = pad.name;
        this.filter();
    }
  }

  /** The plans are shown for a Gamepad API pad whose WebHID twin opened. */
  private replan(pad: TestPad): void {
    const plan = this.plan;
    if (!plan) return;
    // Picked from the cards: checked again with the better identity.
    if (plan.start === "list") {
      this.checkPad(pad);
      return;
    }
    // What detection proposed, accepted: detected again.
    const proposed = this.best(this.detection);
    if (proposed && sameChoice(plan.confirmed, proposed)) {
      this.detect(pad);
      return;
    }
    // Picked by the person after "Choose another": kept, and detection is
    // the twin's.
    this.padKey = pad.key;
    this.view.padName = pad.name;
    this.detection = this.identify(pad) ?? this.detection;
    plan.detected = this.best(this.detection);
  }

  /** Whether a decoded WebHID pad is the Gamepad API pad `key` seen through
   * WebHID: the same USB IDs, or, where the Gamepad API hides them (macOS),
   * the same family and product name. With two such pads, the one pressed
   * with it. */
  private isTwin(hid: TestPad, key: string): boolean {
    const info = this.host.hids()?.info(hid.id);
    const gamepads = this.host.gamepads();
    if (!info?.decoded || !gamepads) return false;
    const matches = (id: number): boolean => {
      const other = gamepads.info(id);
      if (!other) return false;
      const { vendor_id: vendor, product_id: product } = other.identity;
      if (vendor != null && product != null) {
        return vendor === info.identity.vendor_id && product === info.identity.product_id;
      }
      return (
        other.family !== undefined &&
        other.family === info.family &&
        sameName(other.identity.product_name, info.identity.product_name)
      );
    };
    const id = Number(key.slice("gamepad:".length));
    if (!matches(id)) return false;
    const all = [...gamepads.devices()].filter(matches);
    if (all.length <= 1) return true;
    const at = this.pressedAt.get(hid.key);
    const other = this.pressedAt.get(key);
    return at !== undefined && other !== undefined && Math.abs(at - other) < TWIN_PRESS_MS;
  }

  /** The open WebHID twin of a Gamepad API pad, if it has one. */
  private hidTwinOf(key: string): TestPad | undefined {
    return this.host.pads().find((pad) => pad.source === "webhid" && pad.open && this.isTwin(pad, key));
  }

  /** Reads the firmware by itself when that changes nothing for the pad:
   * over USB, and over Bluetooth once it sends its full report (macOS's
   * GameController switches a DualSense itself). A Bluetooth pad in its
   * reduced report gets the offer: reading would switch it. */
  private autoFirmware(now: number): void {
    const firmware = this.view.firmware;
    if (firmware?.state !== "pending" || this.view.stage !== "detected") return;
    const form = this.host.pads().find((p) => p.key === this.padKey)?.form;
    if (form === "usb" || form === "bluetooth_full") this.readFirmware();
    else if (form === "bluetooth_reduced" || now - this.firmwareSince > FIRMWARE_WAIT_MS) firmware.state = "offer";
  }

  /** Reads the detected WebHID pad's firmware information, after `before`. */
  private readFirmware(before?: Promise<unknown>): void {
    const firmware = this.view.firmware;
    const key = this.padKey;
    const pad = this.host.pads().find((p) => p.key === key);
    const hids = this.host.hids();
    const info = pad?.source === "webhid" ? hids?.info(pad.id) : undefined;
    const vendor = info?.identity.vendor_id;
    const product = info?.identity.product_id;
    if (!firmware || !pad || !hids || vendor == null || product == null) return;
    const report = this.testing.firmwareReport(vendor, product);
    if (report === undefined) return;
    firmware.state = "reading";
    // The answer counts while the same pad is detected.
    const current = (): boolean => this.padKey === key && this.view.firmware === firmware;
    const silent = (): void => {
      if (!current()) return;
      firmware.state = "silent";
      firmware.text = "It does not answer with firmware information, as Sony's pads do: most likely a compatible pad.";
      this.preferGeneric();
    };
    (before ?? Promise.resolve())
      .catch(() => undefined)
      .then(() => hids.receiveFeatureReport(pad.id, report) as Promise<DataView>)
      .then((data) => {
        if (!current()) return;
        const bytes = new Uint8Array(data.buffer, data.byteOffset, data.byteLength);
        const answer = this.testing.parseFirmware(vendor, product, bytes);
        if (!answer) {
          silent();
          return;
        }
        firmware.state = "answered";
        const hex = (value: number): string => `0x${value.toString(16).padStart(4, "0")}`;
        const update = answer.update === undefined ? "" : `, update ${hex(answer.update)}`;
        firmware.text = `Firmware built ${answer.build} (hardware ${hex(answer.hardware)}, firmware ${hex(answer.firmware)}${update}): it answers as Sony's pads do.`;
        this.settle();
      }, silent);
  }

  /** Goes on to the plans when detection leaves no doubt: one catalog model
   * and mode match the pad's identity, the transport is known, and its
   * firmware answered as Sony's pads do, for the models that have a
   * firmware check. The plans then show the unit, and a way back. */
  private settle(): void {
    const candidates = this.detection?.candidates ?? [];
    const best = candidates[0];
    const model = best && this.model(best.model);
    if (this.view.stage !== "detected" || this.held || this.view.unitError) return;
    if (candidates.length !== 1 || !best || !model || model.generic || best.specificity === 0) return;
    if (best.transport === undefined) return;
    const pad = this.host.pads().find((p) => p.key === this.padKey);
    const info = pad && (pad.source === "gamepad" ? this.host.gamepads()?.info(pad.id) : this.host.hids()?.info(pad.id));
    const vendor = info?.identity.vendor_id;
    const product = info?.identity.product_id;
    const checked = vendor != null && product != null && this.testing.firmwareReport(vendor, product) !== undefined;
    if (checked && this.view.firmware?.state !== "answered") return;
    this.plan = {
      start: "connecting",
      confirmed: this.selection(best.model, best.mode, best.transport, this.view.unit),
      detected: this.best(this.detection),
    };
    this.toPlan(true);
  }

  /** Draws the pad of the detected or running stage, marking what the
   * step asks for. */
  private draw(): void {
    const stage = this.view.stage;
    const container = document.querySelector<HTMLElement>(".test-drawing");
    const key = stage === "running" ? this.sessionPad?.key : this.padKey;
    const model = this.view.model && this.model(this.view.model.id);
    if (!container || !key || !model || (stage !== "detected" && stage !== "running")) return;
    // A generic model is drawn as the pad its mode imitates (a PS5 mode
    // imitates a DualSense).
    const modeId = stage === "running" ? this.plan?.confirmed.mode : this.detection?.candidates[this.view.candidate]?.mode;
    const kind = model.modes.find((mode) => mode.id === modeId)?.kind;
    const family = model.generic && kind === "ps5" ? "dualsense" : model.family;
    const drawingKey = `${key} ${model.id} ${family}`;
    if (this.drawing?.key !== drawingKey) {
      this.drawing = {
        key: drawingKey,
        drawing: new ControllerDrawing(layoutFor(family), model.face_layout),
        targets: "",
      };
    }
    const { drawing } = this.drawing;
    if (drawing.element.parentElement !== container) container.replaceChildren(drawing.element);
    const targets = stage === "running" ? promptTargets(this.view.status) : [];
    if (targets.join() !== this.drawing.targets) {
      this.drawing.targets = targets.join();
      drawing.highlight(targets);
    }
    const state =
      stage === "running" ? this.sessionState : this.host.pads().find((pad) => pad.key === key)?.state;
    if (state) drawing.update(state, false);
  }

  /** Detects a pad: whether it could. */
  private detect(pad: TestPad): boolean {
    const detection = this.identify(pad);
    const best = detection?.candidates[0];
    if (!detection || !best) return false;
    this.padKey = pad.key;
    this.detection = detection;
    this.plan = null;
    this.held = false;
    this.view.autoConfirmed = false;
    this.view.padName = pad.name;
    this.view.idsHidden = false;
    this.view.firmware = null;
    if (pad.source === "gamepad") {
      const info = this.host.gamepads()?.info(pad.id);
      this.view.idsHidden = info !== undefined && info.identity.vendor_id == null;
    } else {
      const info = this.host.hids()?.info(pad.id);
      const vendor = info?.identity.vendor_id;
      const product = info?.identity.product_id;
      if (vendor != null && product != null && this.testing.firmwareReport(vendor, product) !== undefined) {
        this.view.firmware = { state: "pending", bluetooth: info?.transport === "bluetooth", text: "" };
        this.firmwareSince = performance.now();
      }
    }
    this.view.candidates = detection.candidates.map((candidate, index) => ({
      index,
      title: this.describe(candidate.model, candidate.mode, candidate.transport),
    }));
    this.view.candidate = 0;
    this.armed = false;
    this.showCandidate(best);
    this.view.stage = "detected";
    // "Choose another" lists the candidates first.
    this.filter();
    this.settle();
    return true;
  }

  /** Checks a pad against the model and connection picked: whether it could. */
  private checkPad(pad: TestPad): boolean {
    const model = this.view.model;
    const picked = this.picked;
    if (!model || !picked) return false;
    const transport = picked.transport;
    let result: ChoiceResult | undefined;
    try {
      const device = this.testDevice(pad);
      result = device && this.testing.checkChoice(device, model.id, picked.mode, transport);
    } catch {
      return false;
    }
    if (!result) return false;
    this.padKey = pad.key;
    this.view.padName = pad.name;
    this.detection = this.identify(pad);
    this.plan = {
      start: "list",
      confirmed: this.selection(model.id, picked.mode, transport, this.view.unit),
      detected: this.best(this.detection),
    };
    if (result.result === "differs") {
      const seen = result.seen.candidates[0];
      this.view.check = seen
        ? `It looks like ${this.describe(seen.model, seen.mode, seen.transport)} instead.`
        : "It does not look like the controller picked.";
      this.view.stage = "check";
      return true;
    }
    this.view.check = result.result === "not_known" ? "The catalog does not know how this connection looks yet: this report will show it." : null;
    this.toPlan();
    return true;
  }

  private identify(pad: TestPad): Detection | undefined {
    try {
      const device = this.testDevice(pad);
      return device && this.testing.identify(device);
    } catch {
      return undefined;
    }
  }

  /** Puts the generic PlayStation model first: the pad does not answer as
   * Sony's pads do. */
  private preferGeneric(): void {
    const detection = this.detection;
    const best = detection?.candidates[0];
    if (!detection || !best || this.view.stage !== "detected") return;
    const generic = "generic/playstation";
    const mode = best.kind === "ps5" ? "ps5" : "ps4";
    if (best.model === generic) return;
    const index = detection.candidates.findIndex((c) => c.model === generic && c.mode === mode);
    const candidate: DetectedCandidate =
      index >= 0
        ? (detection.candidates.splice(index, 1)[0] as DetectedCandidate)
        : { model: generic, mode, kind: mode, transport: best.transport, specificity: 0, units: [] };
    detection.candidates.unshift(candidate);
    this.view.candidates = detection.candidates.map((c, i) => ({
      index: i,
      title: this.describe(c.model, c.mode, c.transport),
    }));
    this.view.candidate = 0;
    this.showCandidate(candidate);
    this.filter();
  }

  private showCandidate(candidate: DetectedCandidate): void {
    const model = this.model(candidate.model);
    const mode = model?.modes.find((m) => m.id === candidate.mode);
    this.view.model = model
      ? { id: model.id, title: titleOf(model), notes: model.notes ?? "" }
      : null;
    this.view.transports =
      mode?.connections.map((connection) => ({
        transport: connection.transport,
        name: TRANSPORT_NAMES[connection.transport],
      })) ?? [];
    this.offerUnits(candidate.model);
    this.view.choice = {
      title: this.describe(candidate.model, candidate.mode, candidate.transport),
      transportKnown: candidate.transport !== undefined,
    };
  }

  /** Shows the plans; `auto` when they follow detection with nothing to confirm. */
  private toPlan(auto = false): void {
    const plan = this.plan;
    if (!plan) return;
    this.view.autoConfirmed = auto;
    this.view.choice = {
      title: this.describe(plan.confirmed.model, plan.confirmed.mode, plan.confirmed.transport),
      transportKnown: true,
    };
    this.view.stage = "plan";
  }

  private feed(now: number): void {
    const session = this.session;
    if (!session) return;
    const pad = this.sessionPad && this.host.pads().find((p) => p.key === this.sessionPad?.key);
    try {
      if (pad && this.sessionPad?.source === "gamepad") {
        const input = this.host.gamepads()?.testInput(pad.id);
        if (input) session.feed(input, now);
        this.sessionState = input?.state;
      } else if (pad?.open) {
        const input = this.host.hids()?.testInput(pad.id);
        if (input) session.feed(input, now);
        this.sessionState = input?.state;
      }
    } catch {
      // Unplugged since the last sample: its removal comes with the next one.
    }
    this.sendCommands();
    const status = session.status();
    this.view.status = status;
    this.view.promptKey = promptKey(status);
    // macOS takes the Home (PS, Xbox) button: it opens the Games app or
    // Launchpad, and the page stops seeing the pad while it is not in front.
    this.view.promptNote =
      this.view.promptKey === "press:home" && this.host.environment()?.os === "macos"
        ? "macOS may take this button: it opens the Games app (or Launchpad), and this page stops seeing the pad. If it does, come back to this tab and skip this step."
        : "";
    this.view.progress = status.total === 0 ? 100 : Math.round((status.step / status.total) * 100);
    if (status.step !== this.lastStep) {
      this.lastStep = status.step;
      this.view.results = this.resultRows();
    }
    if (status.prompt.kind === "done") this.finish();
  }

  /** Sends the outputs the session asks for to the pad under test. */
  private sendCommands(): void {
    const session = this.session;
    const pad = this.sessionPad;
    if (!session || !pad) return;
    for (const command of session.takeCommands() as OutputCommand[]) {
      // An output that fails shows in the person's answer.
      try {
        if (pad.source === "gamepad") this.host.gamepads()?.send(pad.id, command);
        else this.host.hids()?.send(pad.id, command).catch(() => undefined);
      } catch {
        // The pad lacks this output, or went away.
      }
    }
  }

  /** A pad as the test mode's module reads it; throws when it cannot be tested here. */
  private testDevice(pad: TestPad): TestDevice | undefined {
    return pad.source === "gamepad"
      ? this.host.gamepads()?.testDevice(pad.id, Date.now())
      : this.host.hids()?.testDevice(pad.id, Date.now());
  }

  private reconnected(pad: TestPad, now: number): void {
    const session = this.session;
    if (!session) return;
    try {
      const device = this.testDevice(pad);
      if (device) session.added(device, now);
    } catch {
      return;
    }
    this.sessionPad = { key: pad.key, source: pad.source, id: pad.id };
  }

  private finish(): void {
    // Stops the outputs a stopped step left on.
    this.sendCommands();
    this.view.results = this.resultRows();
    this.view.stage = "summary";
    this.outcome();
  }

  /** The report so far, with a file name no saved report uses. */
  private outcome(): ReturnType<TestSession["outcome"]> | undefined {
    const session = this.session;
    if (!session) return undefined;
    // Names other saved reports use; this session's own keeps its name.
    const names = new Set(this.reports.map((report) => report.fileName));
    if (this.savedName) names.delete(this.savedName);
    let outcome = session.outcome(1);
    for (let n = 2; names.has(outcome.file_name) && n < 1000; n += 1) outcome = session.outcome(n);
    const { pass, fail, skipped, not_applicable: notApplicable, error } = outcome.summary;
    this.view.summary = `${pass} passed, ${fail} failed, ${skipped} skipped, ${notApplicable} not applicable${error ? `, ${error} errors` : ""}.`;
    this.view.review = outcome.review.map((item) => ({
      field: item.field,
      text: item.text,
      // Absent values come as `null` from the JSON-compatible serializer.
      flagged: item.concern != null,
    }));
    this.view.fileName = outcome.file_name;
    return outcome;
  }

  private resultRows(): ResultRow[] {
    return (this.session?.results() ?? []).map((result) => {
      const parts = [];
      if (result.expected != null) parts.push(`expected ${result.expected}`);
      if (result.observed != null) parts.push(`observed ${result.observed}`);
      for (const [name, value] of Object.entries(result.measurements)) {
        parts.push(`${name} ${Math.round(Number(value) * 100) / 100}`);
      }
      return {
        step: result.step,
        status: STATUS_NAMES[result.status] ?? result.status,
        detail: parts.join(" · "),
      };
    });
  }

  private endSession(): void {
    this.session?.free();
    this.session = undefined;
    this.sessionPad = null;
    this.sessionState = undefined;
  }

  private reset(): void {
    if (this.view.stage === "summary") this.endSession();
    // The stage first, so the template never renders a stage without its data.
    this.view.stage = "list";
    this.padKey = null;
    this.detection = undefined;
    this.picked = null;
    this.plan = null;
    this.view.model = null;
    this.view.cards = [];
    this.view.choice = null;
    this.view.candidates = [];
    this.view.check = null;
    this.view.status = null;
    this.view.error = null;
    this.view.idsHidden = false;
    this.view.firmware = null;
    this.view.promptNote = "";
    this.view.autoConfirmed = false;
    this.held = false;
    this.drawing = undefined;
    this.view.stage = "list";
    this.filter();
  }

  private model(id: string): CatalogModel | undefined {
    return this.models.find((model) => model.id === id);
  }

  /** The units of a model this browser knows: the inventory's and those
   * of the saved reports, the one picked last on this machine first. */
  private unitsOf(model: string): string[] {
    const codes = [
      ...this.unitList.filter((unit) => unit.model === model).map((unit) => unit.code),
      ...this.reports.filter((report) => report.model === model).flatMap((report) => (report.unit ? [report.unit] : [])),
    ].filter((code, index, all) => all.indexOf(code) === index);
    const last = readLastUnit(model);
    if (last && codes.includes(last)) return [last, ...codes.filter((code) => code !== last)];
    return codes;
  }

  /** Offers a model's units: `unit`, else the one picked last, else a new
   * one with the proposed code (F4: units are named as they are tested). */
  private offerUnits(model: string, unit?: string): void {
    const used = [
      ...this.unitList.map((known) => known.code),
      ...this.reports.flatMap((report) => (report.unit ? [report.unit] : [])),
    ];
    this.view.unitOptions = this.unitsOf(model);
    try {
      this.view.unitProposal = this.testing.proposeUnitCode(model, used);
    } catch {
      this.view.unitProposal = "";
    }
    this.view.unitError = null;
    this.view.unit = unit ?? this.view.unitOptions[0] ?? (this.view.unitProposal || null);
  }

  private selection(model: string, mode: string, transport: Transport, unit: string | null): TestSelection {
    return { model, mode, transport, unit: unit ?? undefined };
  }

  /** Detection's best candidate as a selection, when it tells a transport. */
  private best(detection: Detection | undefined): TestSelection | undefined {
    const best = detection?.candidates[0];
    if (!best || best.transport === undefined) return undefined;
    return { model: best.model, mode: best.mode, transport: best.transport, unit: best.units[0] };
  }

  private describe(modelId: string, modeId: string, transport: Transport | undefined): string {
    const model = this.model(modelId);
    const mode = model?.modes.find((m) => m.id === modeId);
    const parts = [model ? titleOf(model) : modelId, mode?.name ?? modeId];
    parts.push(transport === undefined ? "connection to confirm" : TRANSPORT_NAMES[transport]);
    return parts.join(" · ");
  }

  /** The list for the search box; detection's candidates first. */
  private filter(): void {
    const text = this.view.search.trim().toLowerCase();
    const candidates = new Set(this.detection?.candidates.map((candidate) => candidate.model) ?? []);
    const rows = this.models
      .filter((model) => !text || `${model.vendor} ${model.name} ${model.id}`.toLowerCase().includes(text))
      .map((model) => ({
        id: model.id,
        title: titleOf(model),
        generic: model.generic,
        units: this.unitList
          .filter((unit) => unit.model === model.id)
          .map((unit) => unit.code)
          .join(", "),
        candidate: candidates.has(model.id),
      }));
    rows.sort((a, b) => Number(b.candidate) - Number(a.candidate));
    this.view.models = rows;
    this.view.units = this.unitList.filter(
      (unit) => !text || `${unit.title} ${unit.notes}`.toLowerCase().includes(text),
    );
  }

  /** The history: the saved test reports, newest first. */
  private refreshHistory(): void {
    this.view.history = this.reports.map((report) => {
      const facts = [
        report.unit,
        this.view.plans.find((plan) => plan.id === report.plan)?.name ?? report.plan,
        [OS_NAMES[report.os] ?? report.os, BROWSER_NAMES[report.browser] ?? report.browser, API_NAMES[report.api] ?? report.api].join(" "),
      ].filter((part): part is string => !!part);
      return {
        id: report.id,
        date: new Date(report.savedAt).toLocaleString(),
        title: this.describe(report.model, report.mode, report.transport as Transport),
        facts: facts.join(" · "),
        summary: `${report.pass} passed, ${report.fail} failed`,
        failed: report.fail > 0,
      };
    });
  }

  /** The picked model's ways to connect, marked tested in this environment. */
  private refreshCards(): void {
    const model = this.view.model && this.model(this.view.model.id);
    if (!model) {
      this.view.cards = [];
      return;
    }
    const environment = this.host.environment();
    const tested = (mode: string, transport: string): boolean =>
      this.reports.some(
        (report) =>
          report.model === model.id &&
          report.mode === mode &&
          report.transport === transport &&
          report.os === environment?.os &&
          report.browser === environment?.browser.engine,
      );
    this.view.cards = model.modes.flatMap((mode) =>
      mode.connections.map((connection) => ({
        key: `${mode.id}/${connection.transport}`,
        mode: mode.id,
        modeName: mode.name,
        transport: connection.transport,
        transportName: TRANSPORT_NAMES[connection.transport],
        modeHowTo: mode.how_to ?? "",
        howTo: connection.how_to ?? "",
        known: connection.known,
        tested: tested(mode.id, connection.transport),
      })),
    );
  }
}
