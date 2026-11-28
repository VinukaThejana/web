import { showUrl, resetForm, freshTurnstileToken } from "./upload-utils.js";

// R2 answers 412 when the presigned `If-None-Match: *` finds an existing object.
const EXISTS_MESSAGE = "A file already exists at this path.";

export async function handleUpload({
	form,
	st,
	sb,
	urlsection,
	urlinput,
	useCDN = false,
}) {
	form.addEventListener("submit", async (e) => {
		e.preventDefault();

		const formData = new FormData(form);
		const captcha = formData.get("cf-turnstile-response");
		const file = formData.get("file");
		const path = formData.get("path");
		const password = formData.get("password");

		if (!captcha || !file || !(file instanceof File) || !path || !password) {
			st.textContent = !captcha
				? "Are you a robot ?"
				: !file
					? "Please select a file to upload."
					: !path
						? "Please select a path."
						: "Please enter a password.";
			return;
		}

		sb.disabled = true;
		st.textContent = "Uploading ... ";

		const response = await fetch("/api/upload/storage", {
			method: "POST",
			headers: { "Content-Type": "application/json" },
			body: JSON.stringify({
				path,
				password,
				"cf-turnstile-response": captcha,
				content_type: file.type || undefined,
				content_length: file.size,
			}),
		});

		const payload = await response.json();

		if (!response.ok || !payload.url) {
			resetForm(
				st,
				sb,
				urlinput,
				urlsection,
				payload.message ?? payload.status ?? "Upload failed.",
			);
			return;
		}

		const s3_url = `https://blob.vinuka.dev/${path}`;

		if (!useCDN) {
			// Upload with progress using XMLHttpRequest
			const xhr = new XMLHttpRequest();
			xhr.open("PUT", payload.url, true);
			if (file.type) xhr.setRequestHeader("Content-Type", file.type);
			xhr.setRequestHeader("If-None-Match", "*");

			xhr.upload.onprogress = (event) => {
				if (event.lengthComputable) {
					const percent = Math.round((event.loaded / event.total) * 100);
					st.textContent = `Uploading: ${percent}%`;
				}
			};

			xhr.onload = () => {
				if (xhr.status >= 200 && xhr.status < 300) {
					showUrl(s3_url, urlsection, urlinput, st, sb);
				} else if (xhr.status === 412) {
					resetForm(st, sb, urlinput, urlsection, EXISTS_MESSAGE);
				} else {
					resetForm(st, sb, urlinput, urlsection);
				}
			};

			xhr.onerror = () => {
				resetForm(st, sb, urlinput, urlsection);
			};

			xhr.send(file);
			return;
		}

		// If using CDN (2-step process)
		const s3 = await fetch(payload.url, {
			method: "PUT",
			headers: {
				...(file.type ? { "Content-Type": file.type } : {}),
				"If-None-Match": "*",
			},
			body: file,
		});

		if (!s3.ok) {
			resetForm(
				st,
				sb,
				urlinput,
				urlsection,
				s3.status === 412 ? EXISTS_MESSAGE : undefined,
			);
			return;
		}

		// A Turnstile token is single use, so the CDN step needs a new one.
		st.textContent = "Verifying ... ";
		const cdnCaptcha = await freshTurnstileToken();
		if (!cdnCaptcha) {
			resetForm(st, sb, urlinput, urlsection, "Are you a robot ?");
			return;
		}

		const cdn = await fetch("/api/upload/cdn", {
			method: "POST",
			headers: { "Content-Type": "application/json" },
			body: JSON.stringify({
				path,
				password,
				url: s3_url,
				"cf-turnstile-response": cdnCaptcha,
			}),
		});

		const content = await cdn.json();

		if (!cdn.ok || !content.url) {
			resetForm(
				st,
				sb,
				urlinput,
				urlsection,
				content.message ?? content.status ?? "Upload failed.",
			);
			return;
		}

		showUrl(content.url, urlsection, urlinput, st, sb);
	});
}
