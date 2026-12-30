// Called only by Lira. No page-to-host messages, permanent listeners or storage.
((mode, target, progress) => {
    const videos = Array.from(document.querySelectorAll("video"));
    // Common custom players wrap their media in an open shadow root.
    if (!videos.length) {
        for (const host of document.querySelectorAll("video-js,media-player,media-controller,mux-player,shreddit-player,amp-video,player-container")) {
            if (host.shadowRoot) videos.push(...host.shadowRoot.querySelectorAll("video"));
        }
    }
    const at = v => {
        if (!v || !v.videoWidth || v.ended || v.error || v.readyState < 1) return -1;
        const r = v.getBoundingClientRect();
        if (v.paused && !v.currentTime && (r.width < 120 || r.height < 68)) return -1;
        return (v === document.pictureInPictureElement ? 1e10 : 0) +
            (v.paused ? 0 : 1e9) + Math.min(1e8, r.width*r.height);
    };
    let i = target;
    if (mode === "probe" || i < 0) {
        let best = -1;
        for (let j = 0; j < videos.length; j++) {
            const score = at(videos[j]);
            if (score > best) { best = score; i = j; }
        }
        if (best === -1) return null;
    }
    const v = videos[i];
    if (!v || v.error || (v.ended && mode !== "toggle")) return null;
    switch (mode) {
        case "toggle":
            if (v.paused) v.play().catch(()=>{}); else v.pause();
            break;
        case "seek":
            if (Number.isFinite(v.duration)) v.currentTime = v.duration * progress;
            break;
        case "pip":
            if (document.pictureInPictureElement === v) document.exitPictureInPicture().catch(()=>{});
            else if (document.pictureInPictureEnabled && !v.disablePictureInPicture)
                v.requestPictureInPicture().catch(()=>{});
            break;
    }
    const result = {i, paused:v.paused, pip:document.pictureInPictureElement===v,
        pos:Number.isFinite(v.currentTime) ? v.currentTime : 0,
        duration:Number.isFinite(v.duration) ? v.duration : 0};
    if (mode === "frame" && v.mediaKeys) result.unavailable = true;
    else if (mode === "frame" && v.readyState >= 2 && v.videoWidth) {
        // Never capture the desktop, a whole tab, or pixels blocked by CORS.
        try {
            const c = document.createElement("canvas");
            const g = c.getContext("2d",{alpha:false,willReadFrequently:true});
            const scale = Math.min(400/v.videoWidth,225/v.videoHeight);
            c.width = 400; c.height = 225;
            const w = v.videoWidth*scale, h = v.videoHeight*scale;
            g.drawImage(v,(400-w)/2,(225-h)/2,w,h);
            const bytes = new Uint8Array(g.getImageData(0,0,400,225).data.buffer);
            if (bytes.toBase64) result.pixels = bytes.toBase64();
            else {
                let s = "";
                for (let p = 0; p < bytes.length; p += 16384)
                    s += String.fromCharCode(...bytes.subarray(p,p+16384));
                result.pixels = btoa(s);
            }
        } catch { result.unavailable = true; }
    }
    return result;
})
