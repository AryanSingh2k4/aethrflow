import Nav from "@/components/Nav";
import HeroDemo from "@/components/HeroDemo";
import SpeedRace from "@/components/SpeedRace";
import HowItWorks from "@/components/HowItWorks";
import ProfileDemo from "@/components/ProfileDemo";
import Faq from "@/components/Faq";
import Reveal from "@/components/Reveal";
import { Lockup, Mark } from "@/components/Brand";
import {
  ArrowDown,
  ArrowRight,
  GitHubIcon,
  Keycap,
  Tick,
  WindowsGlyph,
} from "@/components/Icons";
import {
  CHANGELOG_URL,
  DOWNLOAD_URL,
  ENTERPRISE_URL,
  REPO_URL,
  VERSION,
} from "@/lib/links";

const APPS = [
  "Gmail",
  "Slack",
  "Word",
  "Notion",
  "VS Code",
  "Teams",
  "Outlook",
  "Obsidian",
  "Docs",
  "ChatGPT",
  "Linear",
  "Windows Terminal",
  "Cursor",
  "Excel",
];

function ScribbleStar() {
  return (
    <svg className="scribble-star" viewBox="0 0 24 24" width="20" height="20" aria-hidden="true">
      <path
        d="M12 2.5c.4 4.2.3 8.4-.2 12.6M3.5 8c3.4 1.7 6.9 3.1 10.5 4M20.5 7.5c-3 2.3-6 4.2-9.3 5.7M6 20.5c2-2.7 4.1-5.0 6.4-6.9"
        fill="none"
        stroke="currentColor"
        strokeWidth="1.8"
        strokeLinecap="round"
      />
    </svg>
  );
}

function SparkUnderline() {
  return (
    <svg className="spark-underline" viewBox="0 0 240 16" preserveAspectRatio="none" aria-hidden="true">
      <path
        d="M4 11C38 4 76 5 112 8c36 3 78 5 124-3"
        fill="none"
        stroke="currentColor"
        strokeWidth="4"
        strokeLinecap="round"
      />
    </svg>
  );
}

export default function Home() {
  return (
    <>
      <Nav />
      <main id="top">
        {/* ---------------------------------------------------------------- HERO */}
        <section className="hero">
          <div className="hero-watermark" aria-hidden="true">
            <Mark />
          </div>

          <div className="container hero-inner">
            <div className="hero-eyebrow">
              <span className="eyebrow-dot" aria-hidden="true" />
              <span>Offline dictation for Windows</span>
              <span className="eyebrow-sep" aria-hidden="true">
                /
              </span>
              <span className="eyebrow-beta">v{VERSION} beta</span>
            </div>

            <h1 className="hero-title serif">
              Say it messy.
              <br />
              <span className="hero-title-em">
                Get it <em>clean.</em>
                <SparkUnderline />
              </span>
            </h1>

            <p className="hero-sub">
              Hold <Keycap>Caps Lock</Keycap>, say what you mean, and watch the ums, stutters and
              second thoughts fold away. Clean text lands at your cursor — and your voice never
              leaves your PC.
            </p>

            <div className="hero-ctas">
              <a
                className="btn btn-ink btn-lg"
                href={DOWNLOAD_URL}
                target="_blank"
                rel="noreferrer"
              >
                <WindowsGlyph />
                Download for Windows
              </a>
              <a className="btn btn-ghost btn-lg" href="#how">
                See how it cleans
                <ArrowDown />
              </a>
            </div>

            <p className="hero-fine">
              Free while in beta <span>·</span> No account <span>·</span> No upload{" "}
              <span>·</span> Windows 10 &amp; 11
            </p>
          </div>

          <div className="container">
            <div className="hero-demo-wrap">
              <HeroDemo />
            </div>
          </div>

          <div className="apps-strip" aria-label="Apps Aethr Flow types into">
            <div className="apps-label mono-label">Types into</div>
            <div className="marquee">
              <div className="marquee-track">
                {[0, 1].map((copy) => (
                  <div className="marquee-group" key={copy} aria-hidden={copy === 1}>
                    {APPS.map((app) => (
                      <span className="marquee-item serif" key={`${copy}-${app}`}>
                        {app}
                        <ScribbleStar />
                      </span>
                    ))}
                  </div>
                ))}
              </div>
            </div>
          </div>
        </section>

        {/* ----------------------------------------------------------------- WHY */}
        <section id="why" className="section why">
          <div className="container why-grid">
            <Reveal className="why-copy">
              <p className="kicker">
                <span>01</span> Why voice
              </p>
              <h2 className="h2 serif">
                Your hands top out around 40 words a minute. Your mouth is <em>already</em> at
                150.
              </h2>
              <p className="lede">
                Dictation isn’t a novelty. For long emails, notes, PR descriptions and replies,
                talking is simply faster — as long as the words arrive clean, in the right app,
                without a tidy-up pass afterwards.
              </p>
              <ul className="why-points">
                <li>
                  <span className="point-mark">
                    <Tick />
                  </span>
                  <span>
                    <strong>Clean on arrival.</strong> Fillers, stutters and retractions are gone
                    before the text is typed.
                  </span>
                </li>
                <li>
                  <span className="point-mark">
                    <Tick />
                  </span>
                  <span>
                    <strong>Already in your hands.</strong> The trigger is Caps Lock — a key your
                    pinky already knows.
                  </span>
                </li>
                <li>
                  <span className="point-mark">
                    <Tick />
                  </span>
                  <span>
                    <strong>No clean-up lap.</strong> What lands in the field is what you’d have
                    typed carefully.
                  </span>
                </li>
              </ul>
            </Reveal>

            <Reveal delay={120} className="why-visual">
              <SpeedRace />
            </Reveal>
          </div>
        </section>

        {/* ----------------------------------------------------------------- HOW */}
        <section id="how" className="section how">
          <div className="container">
            <Reveal className="section-head center">
              <p className="kicker kicker-center">
                <span>02</span> How it works
              </p>
              <h2 className="h2 serif">
                It tidies as you speak.
                <br />
                <em>Then it’s just there.</em>
              </h2>
              <p className="lede narrow">
                No modes to pick, no record button to hunt for, no plugins to connect. Three
                things happen between holding a key and getting text.
              </p>
            </Reveal>

            <HowItWorks />
          </div>
        </section>

        {/* ------------------------------------------------------------ FEATURES */}
        <section id="features" className="section features">
          <div className="container">
            <Reveal className="section-head">
              <p className="kicker">
                <span>03</span> Everything else
              </p>
              <h2 className="h2 serif">
                A small tool with a <em>long memory</em> for details.
              </h2>
              <p className="lede narrow">
                The features below exist because dictation fails in boring, predictable ways.
                These are the fixes — all of them local.
              </p>
            </Reveal>

            <div className="bento">
              <Reveal className="bento-card card-caps span-7">
                <p className="card-kicker">The trigger</p>
                <h3 className="card-title serif">One key. That’s the whole interface.</h3>
                <p className="card-body">
                  Caps Lock has been wasted on you for years. Hold it to talk, double-tap for
                  hands-free, tap to stop. The key press is swallowed, so your caps state never
                  flips.
                </p>
                <div className="caps-visual">
                  <div className="caps-key-wrap">
                    <div className="caps-key">
                      <Keycap className="keycap-big">Caps Lock</Keycap>
                      <span className="caps-key-shadow" aria-hidden="true" />
                    </div>
                    <svg className="caps-arrow" viewBox="0 0 120 60" aria-hidden="true">
                      <path
                        d="M6 50C24 12 62 4 108 16M108 16l-13-5M108 16l-9 10"
                        fill="none"
                        stroke="currentColor"
                        strokeWidth="2.2"
                        strokeLinecap="round"
                        strokeLinejoin="round"
                      />
                      <text x="8" y="57" className="caps-arrow-label">
                        your pinky already knows
                      </text>
                    </svg>
                  </div>
                  <ul className="caps-legend">
                    <li>
                      <span className="gesture">Hold</span>
                      <span>push-to-talk while you think aloud</span>
                    </li>
                    <li>
                      <span className="gesture">Double-tap</span>
                      <span>hands-free for long thoughts</span>
                    </li>
                    <li>
                      <span className="gesture">Tap</span>
                      <span>done — the text lands where you were typing</span>
                    </li>
                  </ul>
                </div>
              </Reveal>

              <Reveal className="bento-card span-5" delay={90}>
                <p className="card-kicker">Context</p>
                <h3 className="card-title serif">It knows where you’re typing.</h3>
                <p className="card-body">
                  A sentence spoken into Slack shouldn’t land formatted like a memo. Profiles
                  change the rules to suit the app — and never change your meaning.
                </p>
                <ProfileDemo />
              </Reveal>

              <Reveal className="bento-card span-4">
                <p className="card-kicker">The safety net</p>
                <h3 className="card-title serif">It refuses to invent.</h3>
                <p className="card-body">
                  Optional local LLM cleanup never gets the last word. The diff guard rejects any
                  rewrite that adds, reorders or deletes a word you didn’t take back — so the
                  worst case is clumsy, never wrong.
                </p>
                <div className="guard-visual" aria-hidden="true">
                  <div className="guard-line guard-line-bad">
                    <span className="guard-struck serif">“send it to John on Tuesday”</span>
                    <span className="guard-tag">thrown away</span>
                  </div>
                  <div className="guard-line guard-line-ok">
                    <span className="guard-seal">
                      <Tick />
                    </span>
                    <span className="serif">“send it to Priya on Thursday”</span>
                  </div>
                  <p className="guard-caption">
                    Every surviving word traces back to your speech. 130 eval cases run on every
                    change.
                  </p>
                </div>
              </Reveal>

              <Reveal className="bento-card card-dark span-4" delay={80}>
                <p className="card-kicker">The guardrail</p>
                <h3 className="card-title serif">Password fields get nothing.</h3>
                <p className="card-body">
                  Before typing, Aethr checks the field that has focus. If it looks like a
                  password input, it refuses — and writes nothing to history.
                </p>
                <div className="sticker sticker-block">Not typed: this looks like a password field.</div>
                <p className="card-foot-note">No scribble. No colours. It’s a refusal, not a performance.</p>
              </Reveal>

              <Reveal className="bento-card span-4" delay={140}>
                <p className="card-kicker">The paper trail</p>
                <h3 className="card-title serif">History you can actually read.</h3>
                <p className="card-body">
                  Search every take, filter by profile, and open a reading pane with the final
                  text, raw transcript, fixes, timing and recogniser.
                </p>
                <div className="history-visual">
                  <div className="history-row">
                    <span className="history-text serif">
                      Send it to Priya before the review at 3:30 PM.
                    </span>
                    <span className="history-meta">Email · 0.8s</span>
                  </div>
                  <div className="history-row">
                    <span className="history-text serif">
                      Hey, are we still on for lunch tomorrow? Let’s do 12:30.
                    </span>
                    <span className="history-meta">Chat · 0.6s</span>
                  </div>
                  <div className="history-row">
                    <span className="history-text history-code">
                      invoiceTotal = items.reduce((sum, item) =&gt; sum + item.price, 0)
                    </span>
                    <span className="history-meta">Code · 0.9s</span>
                  </div>
                  <div className="history-foot">
                    <Keycap>Ctrl</Keycap>
                    <span>+</span>
                    <Keycap>Alt</Keycap>
                    <span>+</span>
                    <Keycap>V</Keycap>
                    <span>pastes the newest take again, anywhere</span>
                  </div>
                </div>
              </Reveal>

              <Reveal className="bento-card card-model span-12" delay={80}>
                <div className="model-copy">
                  <p className="card-kicker">The engine</p>
                  <h3 className="card-title serif">
                    Whisper on your PC. Windows as the safety net.
                  </h3>
                  <p className="card-body">
                    Install Whisper Base in one click — resumable, verified against a pinned
                    SHA-256 hash. Until then, the Windows built-in recogniser keeps the app useful
                    with zero downloads. Aethr always tells you plainly which one is listening.
                  </p>
                </div>
                <div className="model-list">
                  <div className="model-row">
                    <div className="model-row-main">
                      <strong>Whisper Base</strong>
                      <span>Recommended default · one-time download</span>
                    </div>
                    <span className="model-pill">Verified</span>
                  </div>
                  <div className="model-row">
                    <div className="model-row-main">
                      <strong>Windows Speech Recognition</strong>
                      <span>Already on your PC · zero downloads · rougher</span>
                    </div>
                    <span className="model-pill model-pill-plain">Fallback</span>
                  </div>
                  <div className="model-row model-row-muted">
                    <div className="model-row-main">
                      <strong>Parakeet TDT 0.6B</strong>
                      <span>On the roadmap · not wired up yet</span>
                    </div>
                    <span className="model-pill model-pill-plain">Later</span>
                  </div>
                  <p className="model-foot">
                    Model files are the only thing Aethr Flow ever downloads.
                  </p>
                </div>
              </Reveal>
            </div>
          </div>
        </section>

        {/* -------------------------------------------------------------- PRIVACY */}
        <section id="privacy" className="section privacy-wrap">
          <div className="container">
            <Reveal className="privacy">
              <div className="privacy-top">
                <p className="kicker kicker-light">
                  <span>04</span> Privacy, by construction
                </p>
                <h2 className="h2 serif">
                  Your voice <em>never</em> leaves this PC.
                </h2>
                <p className="lede light">
                  Cloud dictation asks you to trust a server. Aethr Flow doesn’t need one. Audio,
                  transcripts, history and settings stay on this machine — there is nothing to
                  upload, so there is nothing to leak.
                </p>
              </div>

              <div className="privacy-grid">
                <ul className="privacy-facts">
                  <li>
                    <span className="privacy-num mono-label">01</span>
                    <div>
                      <h3 className="serif">Nothing to sign into.</h3>
                      <p>No account, no device sync, no sign-in screen. Open the app and talk.</p>
                    </div>
                  </li>
                  <li>
                    <span className="privacy-num mono-label">02</span>
                    <div>
                      <h3 className="serif">Nothing phoning home.</h3>
                      <p>No telemetry, no analytics, no crash pings, no “anonymous usage data”.</p>
                    </div>
                  </li>
                  <li>
                    <span className="privacy-num mono-label">03</span>
                    <div>
                      <h3 className="serif">One door, and you hold the key.</h3>
                      <p>
                        The model downloader is the only code that can open a socket, and it runs
                        only when you press Download. Every file is SHA-256 pinned.
                      </p>
                    </div>
                  </li>
                  <li>
                    <span className="privacy-num mono-label">04</span>
                    <div>
                      <h3 className="serif">History stays put.</h3>
                      <p>
                        Dictations live in %APPDATA%\Aethr Flow with 7-day, 30-day or off
                        retention. Password-field takes are never stored at all.
                      </p>
                    </div>
                  </li>
                </ul>

                <div className="privacy-card">
                  <div className="privacy-card-head">
                    <span className="mono-label">While you dictate</span>
                    <span className="privacy-live">
                      <span aria-hidden="true" /> local only
                    </span>
                  </div>
                  <div className="privacy-zero">
                    <span className="serif">0</span>
                    <p>network requests made by Aethr Flow while it listens, cleans and types.</p>
                  </div>
                  <ul className="privacy-rows">
                    <li>
                      <span>Audio uploads</span>
                      <b>none</b>
                    </li>
                    <li>
                      <span>Telemetry or analytics</span>
                      <b>none</b>
                    </li>
                    <li>
                      <span>Account sign-in</span>
                      <b>none</b>
                    </li>
                    <li>
                      <span>Model download</span>
                      <b>only when you press it</b>
                    </li>
                  </ul>
                  <div className="sticker sticker-privacy">Cleaned on this PC.</div>
                </div>
              </div>

              <div className="privacy-foot">
                <p>
                  Air-gapped fleet? Signed MSI, silent install and offline signed licences are in
                  scope.{" "}
                  <a href={ENTERPRISE_URL} target="_blank" rel="noreferrer">
                    Read the enterprise notes <ArrowRight />
                  </a>
                </p>
              </div>
            </Reveal>
          </div>
        </section>

        {/* ----------------------------------------------------------------- BETA */}
        <section id="beta" className="section beta">
          <div className="container beta-grid">
            <Reveal className="beta-copy">
              <p className="kicker">
                <span>05</span> Beta &amp; pricing
              </p>
              <h2 className="h2 serif">
                Free while it’s <em>in beta.</em>
              </h2>
              <p className="lede">
                Every feature works during the 0.x beta — no word cap, no card, no account. When
                1.0 ships, Aethr Flow becomes a one-time purchase, and beta users keep a 50%
                lifetime discount on whatever that price is.
              </p>
              <ul className="beta-points">
                <li>
                  <span className="point-mark">
                    <Tick />
                  </span>
                  <span>
                    <strong>Today:</strong> free. The whole app, no strings.
                  </span>
                </li>
                <li>
                  <span className="point-mark">
                    <Tick />
                  </span>
                  <span>
                    <strong>At 1.0:</strong> planned $39 one-time personal licence. No
                    subscription.
                  </span>
                </li>
                <li>
                  <span className="point-mark">
                    <Tick />
                  </span>
                  <span>
                    <strong>Teams &amp; air-gapped fleets:</strong> per-seat and site licences,
                    signed offline.
                  </span>
                </li>
              </ul>
              <div className="beta-cta">
                <a
                  className="btn btn-ink btn-lg"
                  href={DOWNLOAD_URL}
                  target="_blank"
                  rel="noreferrer"
                >
                  <WindowsGlyph />
                  Download for Windows
                </a>
                <span className="beta-cta-note">
                  Windows 10 &amp; 11
                  <br />
                  v{VERSION} beta
                </span>
              </div>
            </Reveal>

            <Reveal delay={120} className="beta-ticket-wrap">
              <div className="ticket">
                <div className="ticket-head">
                  <span className="ticket-brand serif">Aethr Flow</span>
                  <span className="ticket-stamp">Beta pass</span>
                </div>
                <p className="ticket-title serif">
                  Your words,
                  <br />
                  <em>tidied on arrival.</em>
                </p>
                <div className="ticket-rule" />
                <dl className="ticket-rows">
                  <div>
                    <dt>Version</dt>
                    <dd>{VERSION} beta</dd>
                  </div>
                  <div>
                    <dt>Platform</dt>
                    <dd>Windows 10 &amp; 11</dd>
                  </div>
                  <div>
                    <dt>Price today</dt>
                    <dd>Free</dd>
                  </div>
                  <div>
                    <dt>At 1.0</dt>
                    <dd>50% off, lifetime</dd>
                  </div>
                  <div>
                    <dt>Subscription</dt>
                    <dd>None. Ever.</dd>
                  </div>
                </dl>
                <div className="ticket-foot">
                  <span className="ticket-bars" aria-hidden="true" />
                  <span>No account needed</span>
                </div>
              </div>
            </Reveal>
          </div>
        </section>

        {/* ------------------------------------------------------------------ FAQ */}
        <section id="faq" className="section faq">
          <div className="container faq-grid">
            <Reveal className="faq-intro">
              <p className="kicker">
                <span>06</span> Good questions
              </p>
              <h2 className="h2 serif">
                Asked, answered <em>plainly.</em>
              </h2>
              <p className="lede">
                If something sounds too good to be true, the README and changelog keep us honest —
                including the known limits of a 0.1 beta.
              </p>
              <a className="text-link" href={REPO_URL} target="_blank" rel="noreferrer">
                Read the source on GitHub <ArrowRight />
              </a>
            </Reveal>
            <Reveal delay={80}>
              <Faq />
            </Reveal>
          </div>
        </section>

        {/* ---------------------------------------------------------------- FINAL */}
        <section className="final">
          <div className="container final-inner">
            <Reveal>
              <p className="kicker kicker-center">
                <span>07</span> Your turn
              </p>
              <h2 className="final-title serif">
                Stop typing what you could <em>just say.</em>
              </h2>
              <p className="final-sub">
                Download once. Hold a key. Speak your mind — Aethr Flow handles the rest, on your
                machine.
              </p>
              <div className="final-ctas">
                <a
                  className="btn btn-ink btn-lg"
                  href={DOWNLOAD_URL}
                  target="_blank"
                  rel="noreferrer"
                >
                  <WindowsGlyph />
                  Download for Windows
                </a>
                <a
                  className="btn btn-ghost btn-lg"
                  href={CHANGELOG_URL}
                  target="_blank"
                  rel="noreferrer"
                >
                  Read the changelog
                </a>
              </div>
              <p className="hero-fine">
                Free during beta <span>·</span> No account <span>·</span> No upload
              </p>
            </Reveal>
          </div>
          <svg className="final-wave" viewBox="0 0 1440 90" preserveAspectRatio="none" aria-hidden="true">
            <path
              d="M0 58C90 30 168 74 262 55s148-40 246-12 160 38 256 10 162-44 252-14 154 36 244 10 120-28 180-22"
              fill="none"
              stroke="currentColor"
              strokeWidth="2.4"
              strokeLinecap="round"
            />
          </svg>
        </section>
      </main>

      {/* ---------------------------------------------------------------- FOOTER */}
      <footer className="footer">
        <div className="container">
          <div className="footer-top">
            <div className="footer-brand">
              <Lockup className="footer-lockup" />
              <p>
                Offline dictation for Windows. Hold a key, speak, and cleaned-up text lands where
                your cursor is.
              </p>
              <a
                className="footer-gh"
                href={REPO_URL}
                target="_blank"
                rel="noreferrer"
                aria-label="Aethr Flow on GitHub"
              >
                <GitHubIcon /> GitHub
              </a>
            </div>
            <div className="footer-cols">
              <div>
                <h4>Product</h4>
                <a href="#how">How it works</a>
                <a href="#features">Features</a>
                <a href="#privacy">Privacy</a>
                <a href="#faq">FAQ</a>
              </div>
              <div>
                <h4>Elsewhere</h4>
                <a href={DOWNLOAD_URL} target="_blank" rel="noreferrer">
                  Download
                </a>
                <a href={CHANGELOG_URL} target="_blank" rel="noreferrer">
                  Changelog
                </a>
                <a href={ENTERPRISE_URL} target="_blank" rel="noreferrer">
                  Enterprise notes
                </a>
                <a href={`${REPO_URL}/blob/main/README.md`} target="_blank" rel="noreferrer">
                  README &amp; known limits
                </a>
              </div>
            </div>
          </div>
          <div className="footer-bottom">
            <p>© 2026 Aethr Flow. Independent product — not affiliated with Wispr Flow or Microsoft.</p>
            <p className="footer-tag serif">
              Say it messy. <em>Get it clean.</em>
            </p>
          </div>
        </div>
      </footer>
    </>
  );
}
