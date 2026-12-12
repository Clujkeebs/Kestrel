/** The live Kestrel Cloud: sign up and your OS opens in the browser. */
export const APP = "https://kestrel-runner-production.up.railway.app/?start";
export const REPO = "https://github.com/clujkeebs/kestrel";
export const RELEASES = `${REPO}/releases/latest`;
// The repo has no LICENSE file yet; point at the canonical Apache-2.0 text until it does.
export const LICENSE = "https://www.apache.org/licenses/LICENSE-2.0";
export const ISSUES = `${REPO}/issues`;

export const INSTALL_UNIX = "curl -fsSL https://kestrel-site-production.up.railway.app/install.sh | sh";
export const INSTALL_WIN = "irm https://kestrel-site-production.up.railway.app/install.ps1 | iex";
