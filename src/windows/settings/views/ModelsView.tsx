import * as React from "react";
import { motion } from "framer-motion";
import { Boxes, CircleAlert, FolderOpen, Lock } from "lucide-react";

import { Button, EmptyState, Sticker } from "@/components/ui";
import { useToast } from "@/components/ui/Toast";
import { bridge } from "@/lib/api";

const EASE: [number, number, number, number] = [0.22, 1, 0.36, 1];

/* ------------------------------------------------------------------ */
/* Model-management surface                                            */
/* ------------------------------------------------------------------ */

interface ModelStatus {
  id: string;
  label: string;
  filename: string;
  installed: boolean;
  verified: boolean;
  bytes: number;
  expectedBytes: number;
  required: boolean;
}

interface ModelProgress {
  id: string;
  downloaded: number;
  total: number;
}

interface ModelRuntime {
  engine: string;
  ready: boolean;
  whisper?: boolean;
  message: string;
}

interface ModelsBridge {
  modelStatus(): Promise<ModelStatus[]>;
  verifyModels(): Promise<ModelStatus[]>;
  downloadModels(): Promise<void>;
  downloadModel(id: string): Promise<void>;
  onModelProgress(cb: (p: ModelProgress) => void): Promise<() => void>;
  openModelsFolder(): Promise<void>;
  modelRuntime(): Promise<ModelRuntime>;
}

const api = bridge as unknown as typeof bridge & ModelsBridge;

const MB = 1024 * 1024;

function megabytes(bytes: number): string {
  return `${(Math.max(0, bytes) / MB).toFixed(1)} MB`;
}

function counterText(downloaded: number, total: number): string {
  const got = (Math.max(0, downloaded) / MB).toFixed(1);
  const size =
    total >= 1024 * MB
      ? `${(total / MB / 1024).toFixed(2)} GB`
      : `${Math.round(Math.max(0, total) / MB)} MB`;
  return `${got} / ${size}`;
}

function marked(ids: string[]): Record<string, true> {
  return ids.reduce<Record<string, true>>((acc, id) => {
    acc[id] = true;
    return acc;
  }, {});
}

function PaneHeader() {
  return (
    <header style={{ paddingBottom: 30 }}>
      <h1 className="h1">Models</h1>
      <p
        className="muted"
        style={{ marginTop: 10, fontSize: 15, lineHeight: 1.55, maxWidth: "48ch" }}
      >
        Downloaded once, verified, then never touched again. This is the only
        time Aethr uses the network.
      </p>
    </header>
  );
}

function Loading() {
  return (
    <>
      <PaneHeader />
      <div className="col" style={{ gap: 18 }}>
        {[96, 96, 96, 96].map((width, i) => (
          <span
            key={i}
            style={{
              height: i === 0 ? 46 : 14,
              width: i === 0 ? "100%" : `${width - i * 9}%`,
              borderRadius: i === 0 ? 10 : 7,
              background: "var(--ink-700)",
              opacity: i === 0 ? 0.7 : 0.55,
            }}
          />
        ))}
      </div>
    </>
  );
}

export function ModelsView() {
  const toast = useToast();
  const [models, setModels] = React.useState<ModelStatus[] | null>(null);
  const [runtime, setRuntime] = React.useState<ModelRuntime | null>(null);
  const [progress, setProgress] = React.useState<Record<string, ModelProgress>>(
    {}
  );
  const [pending, setPending] = React.useState<Record<string, true>>({});
  const [bulk, setBulk] = React.useState(false);
  const [error, setError] = React.useState<string | null>(null);
  const [attempt, setAttempt] = React.useState(0);
  const [verifying, setVerifying] = React.useState(false);
  const [verifyNote, setVerifyNote] = React.useState<string | null>(null);

  React.useEffect(() => {
    let alive = true;

    Promise.all([api.modelStatus(), api.modelRuntime()])
      .then(([status, state]) => {
        if (!alive) return;
        setModels(status);
        setRuntime(state);
      })
      .catch(() => {
        if (!alive) return;
        setModels([]);
        setRuntime(null);
        setError("Aethr couldn't read the model manifest.");
      });

    return () => {
      alive = false;
    };
  }, [attempt]);

  React.useEffect(() => {
    let alive = true;
    let stop: (() => void) | null = null;

    api
      .onModelProgress((p) => {
        setProgress((prev) => ({ ...prev, [p.id]: p }));
      })
      .then((unsubscribe) => {
        if (alive) stop = unsubscribe;
        else unsubscribe();
      })
      .catch(() => {
        /* Without progress events the pane still shows an indeterminate bar. */
      });

    return () => {
      alive = false;
      stop?.();
    };
  }, []);

  const busy = bulk || Object.keys(pending).length > 0 || verifying;

  const forget = React.useCallback((id: string) => {
    setProgress((prev) => {
      if (!(id in prev)) return prev;
      const next = { ...prev };
      delete next[id];
      return next;
    });
  }, []);

  const release = React.useCallback((id: string) => {
    setPending((prev) => {
      if (!(id in prev)) return prev;
      const next = { ...prev };
      delete next[id];
      return next;
    });
  }, []);

  const openFolder = () => {
    void api.openModelsFolder().catch(() => {
      toast("Couldn't open the models folder.", "info");
    });
  };

  if (!models) return <Loading />;

  const refresh = async () => {
    const [status, state] = await Promise.all([
      api.modelStatus(),
      api.modelRuntime(),
    ]);
    setModels(status);
    setRuntime(state);
  };

  const verifyFiles = async () => {
    if (busy) return;
    setVerifying(true);
    setError(null);
    try {
      const status = await api.verifyModels();
      setModels(status);
      const installed = status.filter((m) => m.installed);
      const bad = installed.filter((m) => !m.verified).length;
      if (installed.length === 0) {
        setVerifyNote("No installed files to verify yet.");
      } else if (bad === 0) {
        setVerifyNote(`${installed.length} of ${installed.length} files verified.`);
      } else {
        setVerifyNote(
          `${bad} ${bad === 1 ? "file does" : "files do"} not match their checksum. Reinstall the affected model.`
        );
      }
    } catch {
      setVerifyNote(null);
      setError("Couldn't verify the installed files.");
    } finally {
      setVerifying(false);
    }
  };

  const downloadAll = async () => {
    if (busy) return;
    setBulk(true);
    setError(null);
    setVerifyNote(null);
    setProgress({});
    setPending(
      marked(
        models.filter((m) => !m.installed && m.required).map((m) => m.id)
      )
    );

    try {
      await api.downloadModels();
      await refresh();
      toast("Recognizer installed. Aethr works offline now.");
    } catch (err) {
      setError(
        err instanceof Error && err.message
          ? err.message
          : "The download didn't finish. Check your connection and try again."
      );
    } finally {
      setBulk(false);
      setPending({});
      setProgress({});
    }
  };

  const downloadOne = async (model: ModelStatus) => {
    if (busy) return;
    setError(null);
    setVerifyNote(null);
    setPending(marked([model.id]));
    forget(model.id);

    try {
      await api.downloadModel(model.id);
      await refresh();
      toast(`${model.label} installed.`);
    } catch (err) {
      setError(
        err instanceof Error && err.message
          ? err.message
          : "The download didn't finish. Check your connection and try again."
      );
    } finally {
      release(model.id);
      forget(model.id);
    }
  };

  const recogniserReady = runtime?.whisper === true || runtime?.ready === true;
  const whisperInstalled = runtime?.whisper === true;
  const whisperMissing = runtime?.whisper === false;
  const needsInstall = !whisperInstalled;

  const installedBytes = models.reduce(
    (sum, m) => sum + (m.installed ? m.bytes : 0),
    0
  );
  const installedCount = models.filter((m) => m.installed).length;
  const requiredExpected = models
    .filter((m) => !m.installed && m.required)
    .reduce((sum, m) => sum + m.expectedBytes, 0);

  const progressRows = Object.values(progress).filter(
    (p) => p.total > 0 || p.downloaded > 0
  );
  const downloadedBytes = progressRows.reduce((s, p) => s + p.downloaded, 0);
  const reportedTotal = progressRows.reduce((s, p) => s + p.total, 0);
  const totalBytes = reportedTotal > 0 ? reportedTotal : requiredExpected;
  const percent =
    totalBytes > 0
      ? Math.min(100, Math.round((downloadedBytes / totalBytes) * 100))
      : 0;

  const runtimeMessage = !recogniserReady
    ? runtime?.message ??
      "Download the recogniser once. After that, dictation never touches the network."
    : whisperMissing
      ? "Using the built-in Windows recogniser. Whisper is more accurate — install it below."
      : "Audio and text stay on this machine. Nothing is uploaded, ever.";

  return (
    <>
      <PaneHeader />

      {/* ---------------- Runtime ---------------- */}
      <section
        style={{
          paddingBottom: 26,
          borderBottom: "1px solid var(--line)",
        }}
      >
        <div
          className="row"
          style={{
            alignItems: "flex-start",
            gap: 16,
            rowGap: 16,
            flexWrap: "wrap",
          }}
        >
          <div
            className="row grow"
            style={{ alignItems: "flex-start", gap: 16, minWidth: 260 }}
          >
            <Sticker
              tone={recogniserReady ? "cleaned" : "blocked"}
              tilt={recogniserReady ? "left" : "right"}
            >
              {recogniserReady ? "Ready" : "No recogniser"}
            </Sticker>

            <div className="col" style={{ gap: 5, minWidth: 0 }}>
              {runtime?.engine && (
                <span
                  className="mono"
                  style={{ color: "var(--text-tertiary)" }}
                >
                  {runtime.engine}
                </span>
              )}
              <span
                style={{
                  fontSize: 15,
                  lineHeight: 1.55,
                  color: "var(--text-secondary)",
                  maxWidth: "46ch",
                }}
              >
                {runtimeMessage}
              </span>
            </div>
          </div>

          {needsInstall ? (
            <Button
              type="button"
              variant="primary"
              onClick={() => void downloadAll()}
              disabled={busy}
              style={{ flexShrink: 0 }}
            >
              Install Whisper
            </Button>
          ) : (
            <Button
              type="button"
              variant="ghost"
              onClick={() => void verifyFiles()}
              disabled={busy}
              style={{ flexShrink: 0 }}
            >
              {verifying ? "Verifying…" : "Verify files"}
            </Button>
          )}
        </div>

        {verifyNote && (
          <p
            style={{
              marginTop: 12,
              fontSize: 14,
              lineHeight: 1.5,
              color: "var(--text-secondary)",
            }}
          >
            {verifyNote}
          </p>
        )}

        {bulk && (
          <div style={{ marginTop: 18 }}>
            <div
              className="row between"
              style={{ marginBottom: 7, gap: 12 }}
            >
              <span
                className="mono muted tnum"
                style={{ fontSize: 13 }}
              >
                {megabytes(downloadedBytes)} / {megabytes(totalBytes)}
              </span>
              <span
                className="mono tnum"
                style={{ fontSize: 13, color: "var(--text-secondary)" }}
              >
                {percent}%
              </span>
            </div>
            <div
              role="progressbar"
              aria-label="Model download"
              aria-valuemin={0}
              aria-valuemax={100}
              aria-valuenow={percent}
              style={{
                height: 6,
                borderRadius: 3,
                background: "var(--ink-600)",
                overflow: "hidden",
              }}
            >
              <motion.div
                initial={false}
                animate={{ width: `${percent}%` }}
                transition={{ duration: 0.3, ease: EASE }}
                style={{
                  height: "100%",
                  borderRadius: 3,
                  background: "var(--oxblood)",
                }}
              />
            </div>
          </div>
        )}
      </section>

      {error && (
        <div
          className="hint-bar"
          style={{
            borderTop: "none",
            marginTop: 16,
            fontSize: 15,
            color: "var(--oxblood)",
          }}
        >
          <CircleAlert style={{ color: "var(--oxblood)" }} />
          <span>{error}</span>
        </div>
      )}

      {models.length === 0 ? (
        <div style={{ marginTop: 8 }}>
          <EmptyState
            icon={<Boxes />}
            title="No models listed"
            body="The recogniser manifest couldn't be read. Reopen settings to try again."
            action={
              <Button
                type="button"
                variant="ghost"
                onClick={() => {
                  setModels(null);
                  setError(null);
                  setAttempt((n) => n + 1);
                }}
              >
                Check again
              </Button>
            }
          />
        </div>
      ) : (
        <>
          {/* ---------------- Manifest ---------------- */}
          <div style={{ marginTop: 26 }}>
            <div
              className="row between"
              style={{ gap: 16, paddingBottom: 4 }}
            >
              <span style={{ fontSize: 15, fontWeight: 600 }}>Recognizer</span>
              <span className="muted tnum" style={{ fontSize: 14 }}>
                {installedCount} of {models.length}
              </span>
            </div>

            <p
              style={{
                margin: "8px 0 6px",
                fontSize: 15,
                lineHeight: 1.55,
                color: "var(--text-secondary)",
                maxWidth: "54ch",
              }}
            >
              Base is the fast default for most machines. Small is slower and
              helps with difficult audio; Tiny is for slower PCs.
            </p>

            <div className="list">
              {models.map((model) => {
                const live = progress[model.id];
                const isPending =
                  pending[model.id] === true || (bulk && live !== undefined);
                const rowTotal = live?.total || model.expectedBytes;
                const rowDownloaded = live?.downloaded ?? 0;
                const rowPercent =
                  rowTotal > 0
                    ? Math.min(
                        100,
                        Math.round((rowDownloaded / rowTotal) * 100)
                      )
                    : 0;
                const unavailable =
                  model.id.startsWith("parakeet-") ||
                  model.expectedBytes <= 0;

                return (
                  <div key={model.id} className="list-row">
                    <div
                      className="col grow"
                      style={{ gap: 3, minWidth: 0 }}
                    >
                      <div
                        className="row gap-2"
                        style={{ minWidth: 0 }}
                      >
                        <span
                          style={{
                            fontSize: 15,
                            fontWeight: 600,
                            color: "var(--text-strong)",
                            overflow: "hidden",
                            textOverflow: "ellipsis",
                            whiteSpace: "nowrap",
                          }}
                        >
                          {model.label}
                        </span>
                        {model.required && (
                          <span
                            style={{
                              fontSize: 14,
                              color: "var(--text-tertiary)",
                              flexShrink: 0,
                            }}
                          >
                            Required
                          </span>
                        )}
                        {model.id === "whisper-base.en" && (
                          <span
                            style={{
                              fontSize: 14,
                              color: "var(--text-secondary)",
                              flexShrink: 0,
                            }}
                          >
                            Recommended
                          </span>
                        )}
                      </div>
                      <span
                        className="mono"
                        title={model.filename}
                        style={{
                          color: "var(--text-secondary)",
                          overflow: "hidden",
                          textOverflow: "ellipsis",
                          whiteSpace: "nowrap",
                        }}
                      >
                        {model.filename}
                      </span>
                    </div>

                    <span
                      className="mono muted tnum"
                      style={{
                        flexShrink: 0,
                        minWidth: 66,
                        textAlign: "right",
                      }}
                    >
                      {megabytes(model.bytes || model.expectedBytes)}
                    </span>

                    {isPending ? (
                      <div
                        className="col"
                        style={{
                          alignItems: "flex-end",
                          gap: 7,
                          flexShrink: 0,
                          width: 148,
                        }}
                      >
                        <span
                          className="mono tnum"
                          style={{
                            fontSize: 13,
                            color: "var(--text-secondary)",
                          }}
                        >
                          {counterText(rowDownloaded, rowTotal)}
                        </span>
                        <div
                          role="progressbar"
                          aria-label={`${model.label} download`}
                          aria-valuemin={0}
                          aria-valuemax={100}
                          aria-valuenow={rowPercent}
                          style={{
                            width: "100%",
                            height: 4,
                            borderRadius: 2,
                            background: "var(--ink-600)",
                            overflow: "hidden",
                          }}
                        >
                          <motion.div
                            initial={false}
                            animate={{ width: `${rowPercent}%` }}
                            transition={{ duration: 0.3, ease: EASE }}
                            style={{
                              height: "100%",
                              borderRadius: 2,
                              background: "var(--oxblood)",
                            }}
                          />
                        </div>
                      </div>
                    ) : model.installed ? (
                      <div
                        className="col"
                        style={{
                          alignItems: "flex-end",
                          gap: 2,
                          flexShrink: 0,
                          width: 148,
                        }}
                      >
                        <span
                          style={{
                            fontSize: 15,
                            color: "var(--text-tertiary)",
                          }}
                          title={
                            model.verified
                              ? "Installed and verified."
                              : "Installed, but the checksum isn't pinned yet."
                          }
                        >
                          Installed
                        </span>
                        {!model.verified && (
                          <span
                            style={{
                              fontSize: 13,
                              lineHeight: 1.4,
                              color: "var(--text-secondary)",
                              textAlign: "right",
                            }}
                          >
                            checksum not pinned yet
                          </span>
                        )}
                      </div>
                    ) : unavailable ? (
                      <div
                        className="row"
                        style={{
                          width: 148,
                          flexShrink: 0,
                          justifyContent: "flex-end",
                          alignItems: "center",
                          gap: 10,
                        }}
                      >
                        <span
                          style={{
                            fontSize: 15,
                            color: "var(--text-secondary)",
                          }}
                        >
                          Not available
                        </span>
                        <Button
                          type="button"
                          variant="secondary"
                          size="sm"
                          disabled
                          aria-label={`Download ${model.label}`}
                        >
                          Download
                        </Button>
                      </div>
                    ) : (
                      <div
                        className="row"
                        style={{
                          width: 148,
                          flexShrink: 0,
                          justifyContent: "flex-end",
                        }}
                      >
                        <Button
                          type="button"
                          variant="secondary"
                          size="sm"
                          onClick={() => void downloadOne(model)}
                          disabled={busy}
                          aria-label={`Download ${model.label}`}
                        >
                          Download
                        </Button>
                      </div>
                    )}
                  </div>
                );
              })}
            </div>
          </div>

          {/* ---------------- Storage ---------------- */}
          <div
            className="row between"
            style={{ gap: 20, padding: "26px 0 0" }}
          >
            <div className="col" style={{ gap: 3 }}>
              <span style={{ fontSize: 15, fontWeight: 600 }}>Storage</span>
              <span
                className="display tnum"
                style={{ fontSize: 32, lineHeight: 1.15 }}
              >
                {(installedBytes / MB).toFixed(1)} MB
              </span>
              <span
                style={{ fontSize: 15, color: "var(--text-secondary)" }}
              >
                The recogniser and its voice model, in one folder.
              </span>
            </div>

            <Button
              type="button"
              variant="ghost"
              onClick={openFolder}
              style={{ flexShrink: 0 }}
            >
              <FolderOpen />
              Open folder
            </Button>
          </div>
        </>
      )}

      <div className="hint-bar" style={{ marginTop: 30, fontSize: 15 }}>
        <Lock />
        <span>
          After a download finishes, Aethr makes no network requests.
        </span>
      </div>
    </>
  );
}
