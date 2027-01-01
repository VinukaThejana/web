// The admin uploader (templates/admin/assets.html). The browser sends the file
// straight to R2:
//   1. POST /admin/assets/presign {path, content_type, content_length, cdn}
//      -> {url, public_url}: a presigned PUT URL that signs the type, the size
//      and `If-None-Match: *`, so it never replaces an existing object.
//   2. PUT the file to that URL with exactly those headers (R2 answers 412
//      when the path is taken).
//   3. For the CDN destination, POST /admin/assets/cdn {path} -> {url}: the
//      server has Cloudinary fetch the uploaded file.
// The session cookie authenticates steps 1 and 3.
(() => {
	const form = document.querySelector("[data-uploader]");
	if (!form) return;

	const dropzone = form.querySelector("[data-dropzone]");
	const fileInput = form.querySelector("[data-file]");
	const fileName = form.querySelector("[data-file-name]");
	const pathInput = form.querySelector("#path");
	const button = form.querySelector("[data-upload-button]");
	const progress = form.querySelector("[data-progress]");
	const status = form.querySelector("[data-upload-status]");
	const result = document.querySelector("[data-result]");
	const resultUrl = document.getElementById("asset-url");

	// The path last filled in from a file name, so choosing another file
	// replaces it but never a path that was typed.
	let suggestedPath = "";

	// A file name made into a valid object key: lowercase, spaces to dashes,
	// only letters, digits, ".", "_" and "-".
	const keyFromName = (name) =>
		name
			.toLowerCase()
			.replace(/\s+/g, "-")
			.replace(/[^a-z0-9._-]/g, "")
			.replace(/^\.+/, "");

	function useFile(file) {
		fileName.textContent = file ? file.name : "";
		if (file && (!pathInput.value || pathInput.value === suggestedPath)) {
			suggestedPath = keyFromName(file.name);
			pathInput.value = suggestedPath;
		}
	}

	fileInput.addEventListener("change", () => useFile(fileInput.files[0]));
	dropzone.addEventListener("dragover", (event) => {
		event.preventDefault();
		dropzone.dataset.dragging = "";
	});
	dropzone.addEventListener("dragleave", () => delete dropzone.dataset.dragging);
	dropzone.addEventListener("drop", (event) => {
		event.preventDefault();
		delete dropzone.dataset.dragging;
		if (event.dataTransfer.files.length === 0) return;
		fileInput.files = event.dataTransfer.files;
		useFile(fileInput.files[0]);
	});

	// The server's `message` from a JSON error body, or `fallback`.
	async function errorMessage(response, fallback) {
		try {
			const body = await response.json();
			return body.message ?? fallback;
		} catch {
			return response.status === 401 ? "Your session ended; sign in again." : fallback;
		}
	}

	async function postJson(url, body) {
		return fetch(url, {
			method: "POST",
			headers: { "Content-Type": "application/json" },
			body: JSON.stringify(body),
		});
	}

	class PhotoError extends Error {}

	// Avoid flattening animated images or recompressing WebP. Reject embedded
	// EXIF and XMP instead, keeping enough overlap for split chunk names.
	async function hasPhotoMetadata(file) {
		const decoder = new TextDecoder("latin1");
		let tail = "";
		for await (const chunk of file.stream()) {
			const text = tail + decoder.decode(chunk);
			if (/eXIf|EXIF|XMP |XMP DataXMP|XML:com.adobe.xmp|Raw profile type (exif|xmp)/.test(text)) return true;
			tail = text.slice(-32);
		}
		return false;
	}

	// File.type can be empty or inferred from a misleading extension.
	async function withoutMetadata(file) {
		const header = new Uint8Array(await file.slice(0, 64).arrayBuffer());
		const signature = String.fromCharCode(...header);
		const jpeg = header[0] === 0xff && header[1] === 0xd8 && header[2] === 0xff;
		const cameraFormat = /\.(heic|heif|avif|tiff?|dng|cr[23]|nef|arw|raf|rw2|orf)$/i.test(file.name)
			|| /^image\/(heic|heif|avif|tiff|x-.*raw)/i.test(file.type)
			|| /^(II\x2a\x00|MM\x00\x2a|FUJIFILMCCD-RAW)/.test(signature)
			|| (signature.slice(4, 8) === "ftyp" && /heic|heix|hevc|hevx|mif1|msf1|avif|avis|crx /.test(signature.slice(8)));
		if (cameraFormat) throw new PhotoError("Export this camera image as a JPEG before uploading.");
		if (!jpeg) {
			if (/\.jpe?g$|\.jfif$/i.test(file.name) || file.type === "image/jpeg") {
				throw new PhotoError("This file is not a readable JPEG.");
			}
			const webImage = signature.startsWith("\x89PNG") || signature.startsWith("GIF8") || signature.slice(8, 12) === "WEBP";
			if (webImage && await hasPhotoMetadata(file)) {
				throw new PhotoError("Remove EXIF and XMP metadata from this image before uploading.");
			}
			return file;
		}

		// Redrawing removes metadata while retaining the camera orientation.
		const bitmap = await createImageBitmap(file, { imageOrientation: "from-image" });
		const canvas = document.createElement("canvas");
		try {
			const scale = Math.min(1, 4096 / Math.max(bitmap.width, bitmap.height));
			canvas.width = Math.max(1, Math.round(bitmap.width * scale));
			canvas.height = Math.max(1, Math.round(bitmap.height * scale));
			canvas.getContext("2d").drawImage(bitmap, 0, 0, canvas.width, canvas.height);
		} finally {
			bitmap.close();
		}
		const blob = await new Promise((resolve) => canvas.toBlob(resolve, "image/jpeg", 0.9));
		if (blob?.type !== "image/jpeg") throw new Error("Could not redraw this JPEG.");
		return blob;
	}

	// PUTs `file` to the presigned `url`, reporting progress; resolves with
	// the HTTP status (0 when the request failed).
	function put(url, file) {
		return new Promise((resolve) => {
			const xhr = new XMLHttpRequest();
			xhr.open("PUT", url);
			if (file.type) xhr.setRequestHeader("Content-Type", file.type);
			xhr.setRequestHeader("If-None-Match", "*");
			xhr.upload.addEventListener("progress", (event) => {
				if (!event.lengthComputable) return;
				progress.value = Math.round((event.loaded / event.total) * 100);
				status.textContent = `Uploading: ${progress.value}%`;
			});
			xhr.addEventListener("load", () => resolve(xhr.status));
			xhr.addEventListener("error", () => resolve(0));
			xhr.send(file);
		});
	}

	function finish(message, url) {
		status.textContent = message;
		button.disabled = false;
		progress.hidden = true;
		result.hidden = !url;
		resultUrl.value = url ?? "";
	}

	form.addEventListener("submit", async (event) => {
		event.preventDefault();
		const picked = fileInput.files[0];
		const path = pathInput.value.trim();
		const cdn = form.elements.destination.value === "cdn";
		if (!picked) return finish("Choose a file first.");
		if (!path) return finish("Enter a path for the file.");

		button.disabled = true;
		result.hidden = true;
		status.textContent = "Preparing the upload…";

		// Never send the original when its location couldn't be taken out.
		let file;
		try {
			file = await withoutMetadata(picked);
		} catch (error) {
			if (error instanceof PhotoError) return finish(error.message);
			return finish("Could not remove the photo's location, so nothing was uploaded.");
		}

		const presign = await postJson("/admin/assets/presign", {
			path,
			content_type: file.type || undefined,
			content_length: file.size,
			cdn,
		});
		if (!presign.ok) return finish(await errorMessage(presign, "Could not start the upload."));
		const { url, public_url: publicUrl } = await presign.json();

		progress.value = 0;
		progress.hidden = false;
		const uploaded = await put(url, file);
		if (uploaded === 412) return finish("A file already exists at this path.");
		if (uploaded < 200 || uploaded >= 300) return finish("The upload failed. Try again.");

		if (!cdn) return finish("Uploaded.", publicUrl);

		status.textContent = "Sending to Cloudinary…";
		const copied = await postJson("/admin/assets/cdn", { path });
		if (!copied.ok) {
			const message = await errorMessage(copied, "Cloudinary did not take the file.");
			return finish(`Stored in R2, but ${message}`, publicUrl);
		}
		const { url: cdnUrl } = await copied.json();
		finish("Uploaded to R2 and Cloudinary.", cdnUrl);
	});
})();
