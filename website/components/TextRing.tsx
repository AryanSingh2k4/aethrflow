const RAW =
  "um so can you send the the deck to Priya before the review on Friday wait actually Thursday at three thirty p m \u00B7 ";
const CLEAN = "Send it to Priya before the review on Thursday at 3:30 PM. \u00B7 ";

// Circumferences in viewBox units: outer r=286, inner ribbon r=222.
const RAW_LEN = 2 * Math.PI * 286;
const CLEAN_LEN = 2 * Math.PI * 222;

export default function TextRing() {
  // One copy per circle, fitted to the exact circumference so the loop has no seam.
  const raw = RAW.trim();
  const clean = CLEAN.repeat(2).trim();

  return (
    <section className="ring-section" aria-label="Raw speech looping into a clean sentence">
      <div className="ring-viewport">
        <svg
          className="ring-svg"
          viewBox="0 0 620 620"
          role="img"
          aria-label="A looping ribbon of raw speech circling a voice bar and coming back as a clean sentence"
        >
          <defs>
            <path
              id="ring-raw-path"
              d="M 310,310 m -286,0 a 286,286 0 1,1 572,0 a 286,286 0 1,1 -572,0"
            />
            <path
              id="ring-clean-path"
              d="M 310,310 m -222,0 a 222,222 0 1,1 444,0 a 222,222 0 1,1 -444,0"
            />
          </defs>

          <g className="ring-raw-rotor">
            <circle cx="310" cy="310" r="286" className="ring-raw-circle" />
            <text className="ring-raw-text">
              <textPath
                href="#ring-raw-path"
                startOffset="0"
                textLength={RAW_LEN}
                lengthAdjust="spacing"
              >
                {raw}
              </textPath>
            </text>
          </g>

          <g className="ring-clean-rotor">
            <circle cx="310" cy="310" r="222" className="ring-ribbon" />
            <text className="ring-clean-text">
              <textPath
                href="#ring-clean-path"
                startOffset="0"
                textLength={CLEAN_LEN}
                lengthAdjust="spacingAndGlyphs"
              >
                {clean}
              </textPath>
            </text>
          </g>
        </svg>

        <div className="ring-pill" aria-hidden="true">
          <span className="pill-live-dot" />
          <span className="pill-wave">
            {Array.from({ length: 13 }).map((_, i) => (
              <span key={i} style={{ animationDelay: `${(i % 5) * 90}ms` }} />
            ))}
          </span>
          <span className="pill-state">Listening</span>
        </div>
      </div>
    </section>
  );
}
