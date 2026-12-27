// The paper white while the camera looks at it: each picture of the camera is drawn anew by the graphics chip, with the
// light on the paper taken away. That light changes slowly, so it is enough to know it from the last look: what
// moves is always what the camera sees now.

const CORNERS = `
attribute vec2 at;
varying vec2 on;
void main() { on = at; gl_Position = vec4(at.x * 2.0 - 1.0, 1.0 - at.y * 2.0, 0.0, 1.0); }`;

// `light` is made by `shade` in the pdf crate: 1 less how bright the paper is.
const PAPER = `
precision mediump float;
varying vec2 on;
uniform sampler2D seen;
uniform sampler2D light;
uniform vec4 part;
uniform vec2 four[4];
uniform vec2 size;
float inside(vec2 one, vec2 two) {
    vec2 way = normalize((two - one) * size);
    vec2 to = (on - one) * size;
    return way.x * to.y - way.y * to.x;
}
void main() {
    float edge = min(min(inside(four[0], four[1]), inside(four[1], four[2])), min(inside(four[2], four[3]), inside(four[3], four[0])));
    if (edge < 0.0) { gl_FragColor = vec4(0.0); return; }
    vec2 at = part.xy + on * part.zw;
    vec2 near = 1.6 * part.zw / size;
    vec3 dot = texture2D(seen, at).rgb;
    vec3 beside = (texture2D(seen, at + vec2(near.x, 0.0)).rgb + texture2D(seen, at - vec2(near.x, 0.0)).rgb
        + texture2D(seen, at + vec2(0.0, near.y)).rgb + texture2D(seen, at - vec2(0.0, near.y)).rgb) / 4.0;
    vec3 paper = max(1.0 - texture2D(light, on).rgb, 0.12);
    // Thin writing is hardly darker than the paper: what is darker than beside it becomes more so.
    vec3 clean = min(dot / paper, 1.05) + 1.5 * min((dot - beside) / paper, 0.0);
    clean = clamp((clean - 0.4) / 0.54, 0.0, 1.0);
    float much = min(edge / 1.5, 1.0);
    gl_FragColor = vec4(clean * much, much);
}`;

// `null` where the phone cannot do it: then the picture stays as the camera sees it.
export function live(canvas) {
    const gl = canvas.getContext('webgl', {alpha: true, antialias: false, depth: false, stencil: false, desynchronized: true});

    if (!gl)
        return null;

    const program = gl.createProgram();

    for (const [kind, words] of [[gl.VERTEX_SHADER, CORNERS], [gl.FRAGMENT_SHADER, PAPER]]) {
        const shader = gl.createShader(kind);

        gl.shaderSource(shader, words);
        gl.compileShader(shader);
        gl.attachShader(program, shader);
    }

    gl.linkProgram(program);

    if (!gl.getProgramParameter(program, gl.LINK_STATUS))
        return null;

    gl.useProgram(program);
    gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
    gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([0, 0, 1, 0, 0, 1, 1, 1]), gl.STATIC_DRAW);
    gl.enableVertexAttribArray(gl.getAttribLocation(program, 'at'));
    gl.vertexAttribPointer(gl.getAttribLocation(program, 'at'), 2, gl.FLOAT, false, 0, 0);

    const place = name => gl.getUniformLocation(program, name);
    const [part, four, size] = ['part', 'four', 'size'].map(place);
    const textures = ['seen', 'light'].map((name, at) => {
        const texture = gl.createTexture();

        gl.activeTexture(gl.TEXTURE0 + at);
        gl.bindTexture(gl.TEXTURE_2D, texture);

        for (const what of [gl.TEXTURE_WRAP_S, gl.TEXTURE_WRAP_T])
            gl.texParameteri(gl.TEXTURE_2D, what, gl.CLAMP_TO_EDGE);

        for (const what of [gl.TEXTURE_MIN_FILTER, gl.TEXTURE_MAG_FILTER])
            gl.texParameteri(gl.TEXTURE_2D, what, gl.LINEAR);

        gl.uniform1i(place(name), at);
        return texture;
    });
    let isLit = false;

    return {
        // How light it is, as a picture.
        light(picture) {
            gl.activeTexture(gl.TEXTURE1);
            gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, picture);
            isLit = true;
        },

        // `from` is the part of the video that is seen, `corners` are where the paper is on that.
        draw(video, from, corners) {
            if (!isLit || gl.isContextLost())
                return;

            gl.viewport(0, 0, canvas.width, canvas.height);
            gl.activeTexture(gl.TEXTURE0);
            gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGB, gl.RGB, gl.UNSIGNED_BYTE, video);
            gl.uniform4f(part, from[0] / video.videoWidth, from[1] / video.videoHeight, from[2] / video.videoWidth,
                from[3] / video.videoHeight);
            gl.uniform2fv(four, corners.flat());
            gl.uniform2f(size, canvas.width, canvas.height);
            gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
        },

        // Its memory is needed elsewhere.
        end() {
            textures.forEach(texture => gl.deleteTexture(texture));
            gl.getExtension('WEBGL_lose_context')?.loseContext();
        },
    };
}
