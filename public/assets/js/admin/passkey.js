// Passkey sign-in and registration for the admin area (server side:
// src/admin/passkey.rs and src/pages/admin/).
//
// - `button[data-passkey-login]`: signs in with a discoverable passkey; the
//   server redirects to `data-next` afterwards.
// - `form[data-passkey-register="<base>"]`: posts the form's fields as JSON to
//   `<base>/start`, creates a passkey with the returned options, posts it to
//   `<base>/finish` and follows the returned redirect.
//
// Progress and errors are announced in the nearest `[data-passkey-status]`.
(() => {
  "use strict";

  const toBuffer = (base64url) => {
    const base64 = base64url.replace(/-/g, "+").replace(/_/g, "/");
    const padded = base64 + "=".repeat((4 - (base64.length % 4)) % 4);
    return Uint8Array.from(atob(padded), (c) => c.charCodeAt(0)).buffer;
  };

  const toBase64url = (buffer) => {
    let binary = "";
    for (const byte of new Uint8Array(buffer)) binary += String.fromCharCode(byte);
    return btoa(binary).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
  };

  const withIds = (descriptors) =>
    (descriptors || []).map((d) => ({ ...d, id: toBuffer(d.id) }));

  // The JSON options from the server as the WebAuthn API wants them. Browsers
  // without the `parse*FromJSON` helpers get the binary fields decoded by hand.
  const creationOptions = (json) =>
    PublicKeyCredential.parseCreationOptionsFromJSON
      ? PublicKeyCredential.parseCreationOptionsFromJSON(json)
      : {
          ...json,
          challenge: toBuffer(json.challenge),
          user: { ...json.user, id: toBuffer(json.user.id) },
          excludeCredentials: withIds(json.excludeCredentials),
        };

  const requestOptions = (json) =>
    PublicKeyCredential.parseRequestOptionsFromJSON
      ? PublicKeyCredential.parseRequestOptionsFromJSON(json)
      : {
          ...json,
          challenge: toBuffer(json.challenge),
          allowCredentials: withIds(json.allowCredentials),
        };

  // The credential as JSON for the server: `toJSON()`, or the same shape built by hand.
  const credentialJSON = (credential) => {
    if (typeof credential.toJSON === "function") return credential.toJSON();
    const r = credential.response;
    const response = { clientDataJSON: toBase64url(r.clientDataJSON) };
    if (r.attestationObject) {
      response.attestationObject = toBase64url(r.attestationObject);
      response.transports = r.getTransports ? r.getTransports() : [];
    } else {
      response.authenticatorData = toBase64url(r.authenticatorData);
      response.signature = toBase64url(r.signature);
      response.userHandle = r.userHandle ? toBase64url(r.userHandle) : null;
    }
    return {
      id: credential.id,
      rawId: toBase64url(credential.rawId),
      type: credential.type,
      response,
      clientExtensionResults: credential.getClientExtensionResults(),
    };
  };

  const postJSON = async (url, body) => {
    const response = await fetch(url, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      credentials: "same-origin",
      body: JSON.stringify(body),
    });
    const data = await response.json().catch(() => ({}));
    if (!response.ok) throw new Error(data.message || `Request failed (${response.status}).`);
    return data;
  };

  const describe = (error) => {
    switch (error.name) {
      case "NotAllowedError":
        return "The passkey prompt was cancelled or timed out. Try again.";
      case "InvalidStateError":
        return "This authenticator already has a passkey for this account.";
      default:
        return error.message || "Something went wrong. Try again.";
    }
  };

  // Runs one ceremony with `control` disabled, then follows the server's redirect.
  const run = async (control, status, ceremony) => {
    control.disabled = true;
    status.textContent = "Waiting for your passkey…";
    try {
      const { redirect } = await ceremony();
      status.textContent = "Done, redirecting…";
      window.location.assign(redirect);
    } catch (error) {
      status.textContent = describe(error);
      control.disabled = false;
    }
  };

  const statusFor = (element) =>
    element.closest("form, main")?.querySelector("[data-passkey-status]");

  const supported = Boolean(window.PublicKeyCredential && navigator.credentials);

  for (const button of document.querySelectorAll("[data-passkey-login]")) {
    const status = statusFor(button);
    if (!supported) {
      button.disabled = true;
      status.textContent = "This browser does not support passkeys.";
      continue;
    }
    button.addEventListener("click", () =>
      run(button, status, async () => {
        const { ceremony, options } = await postJSON("/admin/login/start", {
          next: button.dataset.next,
        });
        const credential = await navigator.credentials.get({
          publicKey: requestOptions(options.publicKey),
        });
        return postJSON("/admin/login/finish", {
          ceremony,
          credential: credentialJSON(credential),
        });
      }),
    );
  }

  for (const form of document.querySelectorAll("form[data-passkey-register]")) {
    const status = statusFor(form);
    const submit = form.querySelector("[type=submit]");
    if (!supported) {
      submit.disabled = true;
      status.textContent = "This browser does not support passkeys.";
      continue;
    }
    form.addEventListener("submit", (event) => {
      event.preventDefault();
      const base = form.dataset.passkeyRegister;
      const fields = Object.fromEntries(new FormData(form));
      run(submit, status, async () => {
        const { ceremony, options } = await postJSON(`${base}/start`, fields);
        const credential = await navigator.credentials.create({
          publicKey: creationOptions(options.publicKey),
        });
        return postJSON(`${base}/finish`, {
          ceremony,
          credential: credentialJSON(credential),
        });
      });
    });
  }
})();
