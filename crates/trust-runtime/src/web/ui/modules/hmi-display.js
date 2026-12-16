// Generated from editors/vscode/src/hmiBuilder/display by `npm run build:hmi-drawing`; do not edit.
"use strict";
(() => {
  // src/hmiBuilder/display/alarmSound.ts
  var raise = (row) => `${row.path}@${row.since_ms}`;
  var AlarmSound = class {
    constructor(sounds) {
      this.sounds = sounds;
      /** The raises that have sounded once, and the High raises silenced. */
      this.heard = /* @__PURE__ */ new Set();
      this.silenced = /* @__PURE__ */ new Set();
      this.loud = false;
    }
    /** Whether a High alarm sounds now. */
    get sounding() {
      return this.loud;
    }
    /** The alarms after an update. */
    update(summary) {
      if (!this.sounds) return;
      const active = summary?.active ?? [];
      for (const row of active) {
        if (row.sound === "once" && !this.heard.has(raise(row))) {
          this.heard.add(raise(row));
          this.sounds.play("medium");
        }
      }
      const present = new Set(active.map(raise));
      for (const key of [...this.heard, ...this.silenced]) {
        if (!present.has(key)) {
          this.heard.delete(key);
          this.silenced.delete(key);
        }
      }
      const loud = active.some((row) => row.sound === "continuous" && !this.silenced.has(raise(row)));
      if (loud && !this.loud) this.sounds.play("high");
      else if (!loud && this.loud) this.sounds.stop();
      this.loud = loud;
    }
    /** Silence: the High alarms sounding now stop and stay unacknowledged. */
    silence(summary) {
      for (const row of summary?.active ?? []) {
        if (row.sound === "continuous") this.silenced.add(raise(row));
      }
      if (this.loud) this.sounds?.stop();
      this.loud = false;
    }
  };
  function browserSounds(window2) {
    let context;
    let repeat;
    const audio = () => {
      try {
        context ?? (context = new AudioContext());
        if (context.state === "suspended") void context.resume();
        return context;
      } catch {
        return void 0;
      }
    };
    window2.addEventListener("pointerdown", () => void audio(), { capture: true });
    const tone = (frequency, startIn, seconds) => {
      const sound = audio();
      if (!sound) return;
      const oscillator = sound.createOscillator();
      const gain = sound.createGain();
      const start2 = sound.currentTime + startIn;
      oscillator.frequency.value = frequency;
      gain.gain.setValueAtTime(0.2, start2);
      gain.gain.exponentialRampToValueAtTime(1e-4, start2 + seconds);
      oscillator.connect(gain).connect(sound.destination);
      oscillator.start(start2);
      oscillator.stop(start2 + seconds);
    };
    return {
      play(pattern) {
        if (pattern === "medium") {
          tone(660, 0, 0.25);
          tone(660, 0.35, 0.25);
          return;
        }
        if (repeat !== void 0) return;
        const pulse = () => {
          tone(880, 0, 0.2);
          tone(880, 0.3, 0.2);
        };
        pulse();
        repeat = window2.setInterval(pulse, 1500);
      },
      stop() {
        if (repeat !== void 0) window2.clearInterval(repeat);
        repeat = void 0;
      }
    };
  }

  // src/hmiBuilder/drawing/regionCoordinates.ts
  function screenCoordinates(page) {
    if (!page.regions?.length) return page;
    const offsets = new Map(page.regions.flatMap((region) => region.objects.map((id) => [id, region.at])));
    return {
      ...page,
      regions: void 0,
      object: page.object.map((object) => {
        const offset = offsets.get(object.id);
        return offset ? { ...object, at: [object.at[0] + offset[0], object.at[1] + offset[1]] } : object;
      })
    };
  }

  // src/hmiBuilder/display/surfacePatch.ts
  var SVG_NAMESPACE = "http://www.w3.org/2000/svg";
  function steady(style) {
    return style?.replace(/animation-delay: -[0-9.]+ms;?/g, "");
  }
  function patchSurface(surface, page, render, last, values) {
    const element2 = surface.firstElementChild;
    const sameFrame = last !== void 0 && element2 !== null && last.children.length === page.children.length && element2.children.length === page.children.length && sameAttributes(last.attrs, page.attrs);
    if (!sameFrame) {
      values.clear();
      surface.innerHTML = render(page);
      return page;
    }
    page.children.forEach((child, index) => {
      const before = last.children[index], node = element2.children[index];
      if (/\bhmi-value\b/.test(child.attrs.class ?? "") && child.attrs["data-state"] === "confirmed" && child.attrs["data-stale"] !== "true" && sameAttributes(before.attrs, child.attrs)) {
        if (!sameDrawing(before, child)) values.enqueue(node, before, child);
      } else values.immediate(node, before, child);
    });
    return page;
  }
  function sameDrawing(before, after) {
    return before.tag === after.tag && before.text === after.text && before.children.length === after.children.length && sameAttributes(before.attrs, after.attrs) && before.children.every((child, index) => sameDrawing(child, after.children[index]));
  }
  function sameAttributes(before, after) {
    const names = Object.keys(after);
    return names.length === Object.keys(before).length && names.every((name) => before[name] === after[name]);
  }
  function updateNode(drawn, before, after, render) {
    if (before.tag !== after.tag || before.children.length !== after.children.length || before.text === void 0 !== (after.text === void 0)) {
      redrawNode(drawn, after, render);
      return;
    }
    for (const [name, value] of Object.entries(after.attrs)) {
      const was = before.attrs[name];
      if (was === value) continue;
      if (name === "style" && steady(was) === steady(value)) continue;
      drawn.setAttribute(name, value);
    }
    for (const name of Object.keys(before.attrs)) {
      if (!(name in after.attrs)) drawn.removeAttribute(name);
    }
    if (after.text !== void 0) {
      if (before.text !== after.text) {
        const text2 = drawn.firstChild;
        if (text2?.nodeType === 3 && drawn.childNodes.length === 1) text2.nodeValue = after.text;
        else drawn.textContent = after.text;
      }
      return;
    }
    if (drawn.children.length !== after.children.length) {
      redrawNode(drawn, after, render);
      return;
    }
    after.children.forEach((child, index) => updateNode(drawn.children[index], before.children[index], child, render));
  }
  function redrawNode(drawn, node, render) {
    const holder = drawn.ownerDocument.createElementNS(SVG_NAMESPACE, "svg");
    holder.innerHTML = render(node);
    const fresh = holder.firstElementChild;
    if (fresh) drawn.replaceWith(fresh);
  }

  // src/hmiBuilder/display/valuePaintQueue.ts
  var ValuePaintQueue = class {
    constructor(schedule, paint2, perFrame = 96) {
      this.schedule = schedule;
      this.paint = paint2;
      this.perFrame = perFrame;
      this.pending = /* @__PURE__ */ new Map();
      this.scheduled = false;
      this.disposed = false;
    }
    enqueue(element2, before, after) {
      if (this.disposed) return;
      this.pending.set(element2, { before: this.pending.get(element2)?.before ?? before, after });
      this.request();
    }
    immediate(element2, before, after) {
      const actual = this.pending.get(element2)?.before ?? before;
      this.pending.delete(element2);
      if (!this.disposed) this.paint(element2, actual, after);
    }
    /** Paint in the current render turn, sharing its layout pass. Larger pages defer overflow. */
    flush() {
      if (this.disposed) return;
      const batch = [...this.pending].slice(0, this.perFrame);
      for (const [element2, update] of batch) {
        this.pending.delete(element2);
        if (element2.isConnected) this.paint(element2, update.before, update.after);
      }
      this.request();
    }
    clear() {
      this.pending.clear();
    }
    dispose() {
      this.disposed = true;
      this.clear();
    }
    request() {
      if (this.scheduled || this.disposed || !this.pending.size) return;
      this.scheduled = true;
      this.schedule(() => {
        this.scheduled = false;
        this.flush();
      });
    }
  };

  // src/hmiBuilder/drawing/cuts.ts
  var collecting;
  function heard(text2) {
    collecting?.said.add(text2);
    return text2;
  }

  // src/hmiBuilder/drawing/fontMetrics.ts
  var FONT_UNITS = 2048;
  var FONT_CHARS = " !\"#$%&'()*+,-./0123456789:;<=>?@ABCDEFGHIJKLMNOPQRSTUVWXYZ[\\]^_`abcdefghijklmnopqrstuvwxyz{|}~\xA0\xA1\xA2\xA3\xA4\xA5\xA6\xA7\xA8\xA9\xAA\xAB\xAC\xAE\xAF\xB0\xB1\xB2\xB3\xB4\xB5\xB6\xB7\xB8\xB9\xBA\xBB\xBC\xBD\xBE\xBF\xC0\xC1\xC2\xC3\xC4\xC5\xC6\xC7\xC8\xC9\xCA\xCB\xCC\xCD\xCE\xCF\xD0\xD1\xD2\xD3\xD4\xD5\xD6\xD7\xD8\xD9\xDA\xDB\xDC\xDD\xDE\xDF\xE0\xE1\xE2\xE3\xE4\xE5\xE6\xE7\xE8\xE9\xEA\xEB\xEC\xED\xEE\xEF\xF0\xF1\xF2\xF3\xF4\xF5\xF6\xF7\xF8\xF9\xFA\xFB\xFC\xFD\xFE\xFF\u0100\u0101\u0102\u0103\u0104\u0105\u0106\u0107\u0108\u0109\u010A\u010B\u010C\u010D\u010E\u010F\u0110\u0111\u0112\u0113\u0114\u0115\u0116\u0117\u0118\u0119\u011A\u011B\u011C\u011D\u011E\u011F\u0120\u0121\u0122\u0123\u0124\u0125\u0126\u0127\u0128\u0129\u012A\u012B\u012C\u012D\u012E\u012F\u0130\u0131\u0132\u0133\u0134\u0135\u0136\u0137\u0138\u0139\u013A\u013B\u013C\u013D\u013E\u013F\u0140\u0141\u0142\u0143\u0144\u0145\u0146\u0147\u0148\u014A\u014B\u014C\u014D\u014E\u014F\u0150\u0151\u0152\u0153\u0154\u0155\u0156\u0157\u0158\u0159\u015A\u015B\u015C\u015D\u015E\u015F\u0160\u0161\u0162\u0163\u0164\u0165\u0166\u0167\u0168\u0169\u016A\u016B\u016C\u016D\u016E\u016F\u0170\u0171\u0172\u0173\u0174\u0175\u0176\u0177\u0178\u0179\u017A\u017B\u017C\u017D\u017E\u017F\u0374\u0375\u0376\u037A\u037B\u037C\u037D\u037E\u037F\u0384\u0385\u0386\u0387\u0388\u0389\u038A\u038C\u038E\u038F\u0390\u0391\u0392\u0393\u0394\u0395\u0396\u0397\u0398\u0399\u039A\u039B\u039C\u039D\u039E\u039F\u03A0\u03A1\u03A3\u03A4\u03A5\u03A6\u03A7\u03A8\u03A9\u03AA\u03AB\u03AC\u03AD\u03AE\u03AF\u03B0\u03B1\u03B2\u03B3\u03B4\u03B5\u03B6\u03B7\u03B8\u03B9\u03BA\u03BB\u03BC\u03BD\u03BE\u03BF\u03C0\u03C1\u03C2\u03C3\u03C4\u03C5\u03C6\u03C7\u03C8\u03C9\u03CA\u03CB\u03CC\u03CD\u03CE\u03CF\u03D0\u03D1\u03D2\u03D3\u03D4\u03D5\u03D6\u03D7\u03DC\u03DD\u03F0\u03F1\u03F2\u03F3\u03F4\u03F5\u03F6\u03F9\u03FA\u03FC\u03FD\u03FE\u03FF\u0400\u0401\u0402\u0403\u0404\u0405\u0406\u0407\u0408\u0409\u040A\u040B\u040C\u040D\u040E\u040F\u0410\u0411\u0412\u0413\u0414\u0415\u0416\u0417\u0418\u0419\u041A\u041B\u041C\u041D\u041E\u041F\u0420\u0421\u0422\u0423\u0424\u0425\u0426\u0427\u0428\u0429\u042A\u042B\u042C\u042D\u042E\u042F\u0430\u0431\u0432\u0433\u0434\u0435\u0436\u0437\u0438\u0439\u043A\u043B\u043C\u043D\u043E\u043F\u0440\u0441\u0442\u0443\u0444\u0445\u0446\u0447\u0448\u0449\u044A\u044B\u044C\u044D\u044E\u044F\u0450\u0451\u0452\u0453\u0454\u0455\u0456\u0457\u0458\u0459\u045A\u045B\u045C\u045D\u045E\u045F\u2010\u2011\u2012\u2013\u2014\u2015\u2016\u2017\u2018\u2019\u201A\u201B\u201C\u201D\u201E\u201F\u2020\u2021\u2022\u2023\u2024\u2025\u2026\u2027\u2030\u2031\u2032\u2033\u2034\u2035\u2036\u2037\u2038\u2039\u203A\u20AC\u2190\u2191\u2192\u2193\u2212\u2264\u2265";
  var FONT_WIDTHS = {
    400: "0g00gd0qi10110i1jv10n0h20kr0kr0si11n0ge0q60ge0ki0zw0n50yp0z510r0xr0za0w70z70za0ge0h611n11n11n0t31iy13911815k1520y70xl16g16a0fa0wh1280w61fe16v17i10c17i10m10i10q16c1391k212t12m0zs0kr0ki0kr0qt0py0id0vy0yu0wi0yu0x60l20yw0xn0ds0ds0v80ds1du0xm0y40yu0yu0lf0u10im0xn0vz1ak0v20vz0vf0o90ix0o911n0g00gd0wi0yr1580va0fd0wc0xm1g00pt0x511n11w0r60px11n0p50pd0id0xc0ya0ge0f90hb0rg0x519n1c71e60t31391391391391391391kj15k0y70y70y70y70fa0fa0fa0fa15t16v17i17i17i17i17i11n17i16c16c16c16c12m1060z20vy0vy0vy0vy0vy0vy1g70wi0x60x60x60x60ds0ds0ds0ds0x50xm0y40y40y40y40y411n0y40xn0xn0xn0xn0vz0yu0vz1390vy1390vy1390vy15k0wi15k0wi15k0wi15k0wi15214e15t0yu0y70x60y70x60y70x60y70x60y70x616g0yw16g0yw16g0yw16g0yw16a0xn1860xn0fa0ds0fa0ds0fa0ds0fa0ds0fa0ds1br0rk0wh0ds1280v80tw0w60ds0w60ds0w60jc0w00kg0xu0ds16v0xm16v0xm16v0xm16v0xm17i0y417i0y417i0y41l61kv10m0lf10m0lf10m0lf10i0u110i0u110i0u110i0u110q0im10q0le10q0im16c0xn16c0xn16c0xn16c0xn16c0xn16c0xn1k21ak12m0vz12m0zs0vf0zs0vf0zs0vf0hw0f60fb16v0f90wi0wi0wi0h60wh0fd12a1390ge1601e30n31d11dz1dj0fo1391180wx12r0y70zs16a17i0fa1281391fe16v11c17i16a10c13710q12m1e312t1e217t0fa12m11s0uk0xn0fo0xn11s0xw0vz0x80uk0sz0xn0zc0fo0tw10i0xc0xe0vs0y40yf0yu0we0zi0qi0xn1500wd18919s0fo0xn0y40xn19s1281021041271c212712z1ao0tw0xr0ud1581020wi0ds17i0pm0pm15k1fe0yu15k15k15k0y70y71bv0wx15k10i0fa0fa0wh1rc1s01eb12816v0zr15313910r1180wx1am0y71im0z516v16v12816k1fe16a17i16a10c15k10q0zr1b412t15013u1ih1jb1ag1e810y15k1lq10m0vy0xs0w50ot0yw0x61a30s40xn0xn0uu0wq17t0xh0y40xg0yu0wi0qi0vz1330v20xz0wv1as1bm10m15w0vs0wi1by0vj0x60x60xn0ot0wi0u10ds0ds0ds1gl1f00xn0uu0xn0vz0xg0ke0ke10w0sg1kw1kw0r90pr0eu0eu0dq0eu0p20p20ny0p20ry0ry0w00w00ge0ws1d60ge23z2o30co0p611o0co0p611o0pw0lv0lv11x1ia1bg1ia1bg11n11n11n",
    500: "0f60hb0s410c10r1ki1160ht0kz0kz0tm11z0h90qb0h90l110q0nm0z20zo11c0yb0zu0wi0zt0zu0h90hy11z11z11z0u01jw14c11d15q1520yb0xj16j16d0fi0wq1340w61fx17117m10i17q10v10r11516414c1l213v13m10g0kz0l10kz0r40qc0j60wb0z60wu0z60xf0ll0z90y80ec0ec0vt0ec1ej0y80yd0z60z60m00un0jd0y80wp1b60vp0wq0vt0p20jo0p211z0f60hb0wu0za15x0vo0go0wc0y81g00q00ym11z11t0qg0q011z0ph0pv0j60y50y70h90h30hv0rl0ym1ah1cu1ew0u014c14c14c14c14c14c1l315q0yb0yb0yb0yb0fi0fi0fi0fi16a17117m17m17m17m17m11z17m16416416416413m10t0zu0wb0wb0wb0wb0wb0wb1g20wu0xf0xf0xf0xf0ec0ec0ec0ec0xg0y80yd0yd0yd0yd0yd11z0yd0y80y80y80y80wq0z60wq14c0wb14c0wb14c0wb15q0wu15q0wu15q0wu15q0wu15215816a0z60yb0xf0yb0xf0yb0xf0yb0xf0yb0xf16j0z916j0z916j0z916j0z916d0y818r0y80fi0ec0fi0ec0fi0ec0fi0ec0fi0ec1c80so0wq0ec1340vt0v20w60ec0w60ec0w60ke0wa0m50y10ec1710y81710y81710y81710y817m0yd17m0yd17m0yd1lf1kn10v0m010v0m010v0m010r0un10r0un10r0un10r0un1150jd1150mn1150jd1640y81640y81640y81640y81640y81640y81l21b613m0wq13m10g0vt10g0vt10g0vt0ih0fn0fr1710fr0wu0wu0wu0hy0wq0gp13714c0h91731f40oa1e51fj1ek0gb14c11d0x013x0yb10g16d17m0fi13414c1fx17111x17m16d10i13a11513m1ec13v1ec1810fi13m12c0uy0y80gb0y812c0y50wp0xm0uy0tg0y80zg0gb0v211a0y50xx0vs0yd0z20z60wq1000rc0y816h0x01991ac0gb0y80yd0y81ac13410q10r12x1dj12x1471cp0v20xu0uf15x10q0wu0ec17m0q50q515q1fx0z615q15q15q0yb0yb1c70x015q10r0fi0fi0wq1rf1s11ei13417111015614c10s11d0x01bj0yb1ko0zo17117113416l1fx16d17m16d10i15q1151101b913v15w13z1j21k51ap1ew11715q1m910v0wb0y30wd0p40zs0xf1b40sl0y80y80vm0xa18m0y30yd0xx0z60wu0rc0wq14s0vp0z30xb1bi1cl11a1780wd0wu1cf0vz0xf0xf0y80p40wu0un0ec0ec0ec1gy1fj0y80vm0y80wq0xx0m70m710v0sg1kw1kw0sw0q70fs0fs0em0fs0qy0qs0pn0qs0tp0tp0uc0uc0h90yj1fs0h92502pi0dn0r614o0dn0r614o0ro0mr0mr1291ia1ct1ia1ct11z11z11z",
    550: "0er0ht0sy10h10v1kt11f0i60l40l40u51250hp0qe0hp0lb1140nu0z90zx11m0yk1040wn1041040hp0ic1251251250ug1kd14v11g15t1530yd0xh16l16e0fm0wv13k0w61g717417o10m17u10z10v11d16014v1lj14f14310s0l40lb0l40r90qj0jk0wh0zc0x00zc0xj0lv0zf0yj0em0em0w40em1ev0yi0yi0zc0zc0mb0uy0jq0yj0x21bg0w10x40w00ph0k10ph1250er0ht0x00zj16a0vv0hb0wc0yi1g00q30zc12511s0q30q11250pn0q40jk0yj0y60hp0i00i50ro0zc1aw1d61f90ug14v14v14v14v14v14v1ld15t0yd0yd0yd0yd0fm0fm0fm0fm16j17417o17o17o17o17o12517o1601601601601431141080wh0wh0wh0wh0wh0wh1g00x00xj0xj0xj0xj0em0em0em0em0xm0yi0yi0yi0yi0yi0yi1250yi0yj0yj0yj0yj0x40zc0x414v0wh14v0wh14v0wh15t0x015t0x015t0x015t0x015315n16j0zc0yd0xj0yd0xj0yd0xj0yd0xj0yd0xj16l0zf16l0zf16l0zf16l0zf16e0yj1910yj0fm0em0fm0em0fm0em0fm0em0fm0em1ch0t70wv0em13k0w40vn0w60em0w60em0w60kx0wg0n00y50em1740yi1740yi1740yi1740yi17o0yi17o0yi17o0yi1lj1kj10z0mb10z0mb10z0mb10v0uy10v0uy10v0uy10v0uy11d0jq11d0n911d0jq1600yj1600yj1600yj1600yj1600yj1600yj1lj1bg1430x414310s0w010s0w010s0w00ir0fw0g01740g00x00x00x00ic0wv0he13o14v0hp17m1fm0ov1ep1gb1f20gm14v11g0x114i0yd10s16e17o0fm13k14v1g717412817o16e10m13c11d1431eg14f1eh1850fm14312n0v50yj0gm0yj12n0ya0x20xu0v50tp0yj0zi0gm0vn11o0yj0y60vs0yi0ze0zc0wx10a0rr0yj1770xb19r1am0gm0yj0yi0yj1am13k11311213a1e913a14t1dq0vn0xv0uh16a1130x00em17o0qf0qf15t1g70zc15t15t15t0yd0yd1cc0x115t10v0fm0fm0wv1rg1s21em13k17411m15814v10s11g0x11c00yd1lp0zx17417413k16m1g716e17o16e10m15t11d11m1bc14f16c1411jd1kl1au1f911b15t1mj10z0wh0y80wh0pa1090xj1bm0su0yj0yj0w00xj1900yf0yi0y60zc0x00rr0x415n0w10zn0xj1bu1d211m17w0wo0x01cn0w70xj0xj0yj0pa0x00uy0em0em0em1h51ft0yj0w00yj0x40y60n40n410u0sg1kw1kw0tp0qf0g90g90f20g90rw0ro0qh0ro0uk0uk0th0th0hp0ze1h30hp25i2q70e50s51660e50s51660sk0n70n712g1ia1dh1ia1dh125125125",
    600: "0ec0ia0tr10m1101l511p0ij0l80l80up12a0i50qh0i50lk11j0o20zg10711w0yu10e0ws10f10e0i50iq12a12a12a0ux1ku15e11i15x1530yg0xg16m16f0fr0wz1400w61gh17717q10p17z11411011k15v15e1m114y14l1140l80lk0l80re0qp0jz0wo0zi0x50zi0xn0m40zl0yu0ew0ew0we0ew1f80yt0yn0zi0zi0ml0v90k30yu0xe1br0wd0xh0w70pv0kf0pv12a0ec0ia0x50zt16m0w20hz0wc0yt1g00q710312a11r0pp0q212a0pt0qd0jz0yy0y50i50iw0if0rq1031ba1dh1fm0ux15e15e15e15e15e15e1ln15x0yg0yg0yg0yg0fr0fr0fr0fr16r17717q17q17q17q17q12a17q15v15v15v15v14l11f10m0wo0wo0wo0wo0wo0wo1fx0x50xn0xn0xn0xn0ew0ew0ew0ew0xs0yt0yn0yn0yn0yn0yn12a0yn0yu0yu0yu0yu0xh0zi0xh15e0wo15e0wo15e0wo15x0x515x0x515x0x515x0x515316216r0zi0yg0xn0yg0xn0yg0xn0yg0xn0yg0xn16m0zl16m0zl16m0zl16m0zl16f0yu19c0yu0fr0ew0fr0ew0fr0ew0fr0ew0fr0ew1cq0tr0wz0ew1400we0w80w60ew0w60ew0w60lg0wl0nu0y80ew1770yt1770yt1770yt1770yt17q0yn17q0yn17q0yn1lo1kf1140ml1140ml1140ml1100v91100v91100v91100v911k0k311k0nv11k0k315v0yu15v0yu15v0yu15v0yu15v0yu15v0yu1m11br14l0xh14l1140w71140w71140w70j10g50g81770g90x50x50x50iq0wz0i214415e0i51851g50pg1f91h31fl0gy15e11i0x21530yg11416f17q0fr14015e1gh17712i17q16f10p13d11k14l1el14y1el1890fr14l12x0vc0yu0gy0yt12x0yf0xe0y10vc0tx0yu0zk0gy0w81220yy0yg0vs0yn0zp0zi0x310j0s60yt17y0xm1a91aw0gy0yt0yn0yt1aw14011f11d13m1ez13m15f1eq0w80xw0ui16m11f0x50ew17q0qp0qp15x1gh0zi15x15x15x0yg0yg1ci0x215x1100fr0fr0wz1ri1s21ep14017712915a15e10s11i0x21ch0yg1mq10717717714016m1gh16f17q16f10p15x11k1291be14y16r1441jo1l01az1fl11g15x1ms1140wo0ye0wl0pg10p0xn1c50t20yu0yu0we0xt19e0yq0yn0yf0zi0x50s60xh16i0wd1070xr1c71dj11y18k0wy0x51cv0wf0xn0xn0yu0pg0x50v90ew0ew0ew1hc1g20yu0we0yu0xh0yf0o00o010t0sg1kw1kw0uj0qn0gq0gq0fi0gq0su0sj0rb0sj0vf0vf0sn0sn0i51091ie0i52612qx0en0t517o0en0t517o0tf0nn0nn12m1ia1e51ia1e512a12a12a",
    650: "0dw0ir0uk10s1151lg11y0ix0lc0lc0v912g0ik0qk0ik0lu11y0ob0zn10g1270z410o0wy10q10o0ik0j412g12g12g0vd1lc15y11l1601530yi0xf16o16g0fv0x414h0w61gr17a17s10s18311911511s15r15y1mj15h15311g0lc0lu0lc0rk0qw0kd0wu0zp0xb0zp0xs0me0zs0z50f60f60wp0f61fk0z40yr0zp0zp0mw0vk0kh0z50xr1c20wp0xv0we0qa0ks0qa12g0dw0ir0xb10216z0w90im0wc0z41g00qa10t12g11q0pc0q412g0q00qm0kd0zc0y40ik0jt0ip0rt10t1bp1dt1fz0vd15y15y15y15y15y15y1lx1600yi0yi0yi0yi0fv0fv0fv0fv17017a17s17s17s17s17s12g17s15r15r15r15r15311r1100wu0wu0wu0wu0wu0wu1fv0xb0xs0xs0xs0xs0f60f60f60f60xx0z40yr0yr0yr0yr0yr12g0yr0z50z50z50z50xv0zp0xv15y0wu15y0wu15y0wu1600xb1600xb1600xb1600xb15316i1700zp0yi0xs0yi0xs0yi0xs0yi0xs0yi0xs16o0zs16o0zs16o0zs16o0zs16g0z519m0z50fv0f60fv0f60fv0f60fv0f60fv0f61cz0ub0x40f614h0wp0ws0w60f60w60f60w60lz0wq0op0yc0f617a0z417a0z417a0z417a0z417s0yr17s0yr17s0yr1ls1kb1190mw1190mw1190mw1150vk1150vk1150vk1150vk11s0kh11s0oi11s0kh15r0z515r0z515r0z515r0z515r0z515r0z51mj1c21530xv15311g0we11g0we11g0we0jb0gd0gg17a0gi0xb0xb0xb0j40x40iq14l15y0ik18p1gn0q21ft1hv1g30h915y11l0x415o0yi11g16g17s0fv14h15y1gr17a12t17s16g10s13f11s1531ep15h1eq18d0fv1531370vj0z50h90z41370yj0xr0y80vj0u60z50zm0h90ws12g0zc0yp0vs0yr1010zp0x910s0sm0z418o0xy1ar1b60h90z40yr0z41b614h11r11p13z1fp13z1611fr0ws0xx0uj16z11r0xb0f617s0qz0qz1601gr0zp1601601600yi0yi1co0x41601150fv0fv0x41rj1s31et14h17a12w15c15y10s11l0x41cx0yi1nr10g17a17a14h16n1gr16g17s16g10s16011s12w1bh15h1771461jz1lf1b31fx11l1601n21190wu0yj0wp0pl1150xs1cn0tb0z50z50ws0y319t0z10yr0yn0zp0xb0sm0xv17c0wp10r0xz1ck1e01291980x90xb1d30wn0xs0xs0z50pl0xb0vk0f60f60f61hi1gc0z50ws0z50xv0yn0ox0ox10s0sg1kw1kw0vc0qv0h70h70fz0h70ts0te0s60te0wb0wb0rt0rt0ik1151jp0ik26j2rm0f40u51960f40u51960ub0o30o312s1ia1eu1ia1eu12g12g12g",
    700: "0dh0j80vd10x1191ls1280ja0lg0lg0vt12m0j00qm0j00m312d0oj0zt10q12h0ze10y0x311110y0j00ji12m12m12m0vu1lt16h11n1631530yk0xe16p16i0fz0x914x0w61h017d17u10v18711d11911z15n16h1n116015l11s0lg0m30lg0rp0r30ks0x10zv0xh0zv0xw0mn0zy0zf0ff0ff0x00ff1fx0zf0yw0zv0zv0n60vv0ku0zf0y41cd0x00y90wl0qo0l50qo12m0dh0j80xh10c17c0wg0ja0wc0zf1g00qe11k12m11o0oz0q512m0q60qu0ks0zq0y20j00kq0iy0rv11k1c41e51gc0vu16h16h16h16h16h16h1m61630yk0yk0yk0yk0fz0fz0fz0fz17817d17u17u17u17u17u12m17u15n15n15n15n15l12211e0x10x10x10x10x10x11fs0xh0xw0xw0xw0xw0ff0ff0ff0ff0y30zf0yw0yw0yw0yw0yw12m0yw0zf0zf0zf0zf0y90zv0y916h0x116h0x116h0x11630xh1630xh1630xh1630xh15316x1780zv0yk0xw0yk0xw0yk0xw0yk0xw0yk0xw16p0zy16p0zy16p0zy16p0zy16i0zf19x0zf0fz0ff0fz0ff0fz0ff0fz0ff0fz0ff1d70uv0x90ff14x0x00xd0w60ff0w60ff0w60mh0wv0pk0yg0ff17d0zf17d0zf17d0zf17d0zf17u0yw17u0yw17u0yw1lw1k711d0n611d0n611d0n61190vv1190vv1190vv1190vv11z0ku11z0p411z0ku15n0zf15n0zf15n0zf15n0zf15n0zf15n0zf1n11cd15l0y915l11s0wl11s0wl11s0wl0jm0gm0go17d0gq0xh0xh0xh0ji0x90je15116h0j01981h60qn1gd1in1gm0hl16h11n0x51690yk11s16i17u0fz14x16h1h017d13417u16i10v13g11z15l1et1601ev18h0fz15l13h0vq0zf0hl0ze13h0yo0y40yf0vq0ue0zf0zo0hl0xd12u0zq0yz0vr0yw10d0zv0xf1110t10ze19f0y91b81bf0hl0ze0yw0ze1bf14x12312014c1gg14c16n1gr0xd0xz0uk17c1230xh0ff17u0r80r81631h00zv1631631630yk0yk1cu0x51631190fz0fz0x91rl1s31ew14x17d13i15d16h10t11n0x51de0yk1os10q17d17d14x16n1h016i17u16i10v16311z13i1bj16017n1491k91lu1b81g911p1631nb11d0x10yo0wt0pr11l0xw1d60tj0zf0zf0x60yd1a70zc0yw0yw0zv0xh0t10y91870x011b0y71cx1ei12l19w0xk0xh1dc0wv0xw0xw0zf0pr0xh0vv0ff0ff0ff1hp1gl0zf0x60zf0y90yw0pt0pt10s0sg1kw1kw0w60r30ho0ho0gf0ho0uq0u90t00u90x60x60qz0qz0j01201l00j02722sc0fm0v51ao0fm0v51ao0v70oj0oj12y1ia1fi1ia1fi12m12m12m",
    800: "0cg0ke0xd11a11k1mk12v0k60lr0lr0x51300k20qt0k20mr13d0p410a11d13610211n0xg11s11n0k20kh1301301300wy1my17s11t16b1540yp0xb16t16l0g90xk1600w61ho17k17z11318h11o11k12i15d17s1o817b16s12m0lr0mr0lr0s20rk0lr0xh10a0xv10a0y60nb10d1050g40g40xq0g41gr1050z810a10a0nw0wm0lq1050z01d30xt0z60x20ro0m20ro1300cg0ke0xv10z1860wx0kv0wc1051g00qm13c13011l0o30q81300ql0rg0lr10q0xz0k20my0jn0s113c1d41ex1h70wy17s17s17s17s17s17s1mv16b0yp0yp0yp0yp0g90g90g90g917t17k17z17z17z17z17z13017z15d15d15d15d16s12u12d0xh0xh0xh0xh0xh0xh1fm0xv0y60y60y60y60g40g40g40g40yh1050z80z80z80z80z81300z81051051051050z610a0z617s0xh17s0xh17s0xh16b0xv16b0xv16b0xv16b0xv15417y17t10a0yp0y60yp0y60yp0y60yp0y60yp0y616t10d16t10d16t10d16t10d16l1051am1050g90g40g90g40g90g40g90g40g90g41dt0w70xk0g41600xq0ys0w60g40w60g40w60ns0x80rm0yo0g417k10517k10517k10517k10517z0z817z0z817z0z81m71jy11o0nw11o0nw11o0nw11k0wm11k0wm11k0wm11k0wm12i0lq12i0qm12i0lq15d10515d10515d10515d10515d10515d1051o81d316s0z616s12m0x212m0x212m0x20kb0h70h817k0hc0xv0xv0xv0kh0xk0l116617s0k21aj1if0s31hq1kj1hv0id17s11t0x817o0yp12m16l17z0g916017s1ho17k13u17z16l11313k12i16s1f417b1f718r0g916s1460w71050id1041460z00z00yx0w70uz1050zt0id0ys13t10q0zm0vr0z811510a0xu11o0u21041b70z11cg1c40id1040z81041c416012x12s1581i81581851j90ys0y20un18612x0xv0g417z0rw0rw16b1ho10a16b16b16b0yp0yp1d80x816b11k0g90g90xk1ro1s51f516017k15115h17s10t11t0x81ej0yp1rb11d17k17k16016p1ho16l17z16l11316b12i1511bp17b18q14f1kz1mv1bk1h312016b1nz11o0xh0z20x30q512p0y61ef0u41051050y50z11b61040z80zh10a0xv0u20z61aa0xt12o0yr1ds1fo13e1bi0ya0xv1dw0xf0y60y61050q50xv0wm0g40g40g41i51h91050y51050z60zh0s10s110q0sg1kw1kw0y60rn0iu0iu0hi0iu0x10we0v20we0za0za0ox0ox0k21441o70k228b2u20gt0xk1ec0gt0xk1ec0xd0pm0pm13d1ia1h51ia1h5130130130"
  };

  // src/hmiBuilder/drawing/measure.ts
  var WIDTHS = Object.entries(FONT_WIDTHS).map(([weight, packed]) => {
    const widths = /* @__PURE__ */ new Map();
    Array.from(FONT_CHARS).forEach(
      (letter, index) => widths.set(letter, parseInt(packed.slice(index * 3, index * 3 + 3), 36))
    );
    return [Number(weight), widths];
  });
  function textWidth(content, size, weight = 400) {
    const widths = WIDTHS.reduce(
      (nearest, entry) => Math.abs(entry[0] - weight) < Math.abs(nearest[0] - weight) ? entry : nearest
    )[1];
    let units = 0;
    for (const letter of content) units += widths.get(letter) ?? FONT_UNITS;
    return units / FONT_UNITS * size;
  }

  // src/hmiBuilder/drawing/speech.ts
  var ENGLISH = { texts: {}, language: "en" };
  var current = ENGLISH;
  var base = ENGLISH;
  function setSpeech(texts, language2) {
    base = { texts, language: language2 };
    current = base;
  }
  function say(word, values = {}) {
    return spoken(fill(current.texts[word] ?? word, values));
  }
  function translate(text2) {
    return spoken(current.texts[text2] ?? text2);
  }
  function tabled(text2) {
    return current.texts[text2] ?? text2;
  }
  function spoken(text2) {
    return heard(current.longest ? lengthen(text2) : text2);
  }
  function lengthen(text2) {
    if (text2.trim() === "") return text2;
    const goal = textWidth(text2, 14) * 1.4;
    let longer = `${text2} `;
    while (textWidth(longer, 14) < goal) longer += "\xB7";
    return longer;
  }
  function displaySpeech() {
    return { texts: base.texts, language: base.language };
  }
  function language() {
    return current.language;
  }
  function fill(text2, values) {
    return text2.replace(/\{([A-Za-z]+)\}/g, (whole, name) => name in values ? String(values[name]) : whole);
  }

  // src/hmiBuilder/display/alarms.ts
  var MAX_RECORDS = 1e3;
  var PRIORITIES = ["high", "medium", "low"];
  async function loadRecords(host2, model, view) {
    if (!model.object.some((object) => object.type === "event-log")) return;
    try {
      const answer = await host2.fetchJson("/api/hmi/alarms");
      if (answer.status === 200 && answer.body && typeof answer.body === "object")
        view.receive(answer.body);
    } catch {
    }
  }
  var AlarmView = class {
    constructor(sounds) {
      this.records = [];
      /** Each alarm list's and event log's tab and page, by object id. */
      this.views = {};
      this.sound = new AlarmSound(sounds);
    }
    /** Silences the High alarms sounding now, without acknowledging them. */
    silence() {
      this.sound.silence(this.summary);
    }
    /** What the drawing gets for alarm lists and event logs, with the operator actions on their way
     * (§13.5 item 4). */
    frame(stale, pending) {
      return { summary: this.summary, records: this.records, stale, views: this.views, pending };
    }
    receive(message) {
      if (message.alarms) {
        this.summary = message.alarms;
        this.sound.update(this.summary);
      }
      if (!Array.isArray(message.events ?? [])) return;
      for (const record of message.events ?? []) {
        if (!this.records.some((known) => known.seq === record.seq)) this.records.push(record);
      }
      this.records.sort((a, b) => a.seq - b.seq);
      if (this.records.length > MAX_RECORDS) this.records.splice(0, this.records.length - MAX_RECORDS);
    }
    /** Fills the top bar's alarm area; while the data is stale it is marked and nothing blinks. */
    drawTopBar(area, stale, painting) {
      const summary = this.summary;
      const key = JSON.stringify([summary ?? null, stale, this.sound.sounding]);
      if (key === this.drawn) return;
      this.drawn = key;
      area.silence.hidden = !this.sound.sounding;
      const annunciating = summary?.active ?? [];
      const top = PRIORITIES.find((priority) => annunciating.some((alarm) => alarm.priority === priority));
      const document2 = area.count.ownerDocument;
      const label = annunciating.length === 0 ? say("No alarms") : annunciating.length === 1 ? say("1 alarm") : say("{count} alarms", { count: annunciating.length });
      area.count.replaceChildren(
        ...top ? [markOf(document2, painting, top)] : [],
        spanOf(document2, "hmi-alarm-label", label),
        ...annunciating.length > 0 ? [numberOf(document2, annunciating.length)] : []
      );
      flag(area.count, "data-count", annunciating.length > 0 ? String(annunciating.length) : void 0);
      flag(area.count, "data-priority", top);
      flag(area.count, "data-blink", !stale && (summary?.unacknowledged ?? 0) > 0 ? "true" : void 0);
      flag(area.count, "data-stale", stale ? "true" : void 0);
      const newest = summary?.newest;
      if (newest) {
        area.newest.replaceChildren(
          markOf(document2, painting, newest.priority),
          spanOf(document2, "hmi-alarm-message", translate(newest.message || newest.path)),
          spanOf(document2, "hmi-alarm-time", painting.time(newest.since_ms))
        );
        area.newest.title = newest.path;
      } else {
        area.newest.replaceChildren();
        area.newest.removeAttribute("title");
      }
      flag(area.newest, "data-priority", newest?.priority);
      flag(area.newest, "data-stale", stale && newest ? "true" : void 0);
      const hidden = [
        [summary?.shelved.length ?? 0, "{count} shelved"],
        [summary?.suppressed.length ?? 0, "{count} suppressed"],
        [summary?.out_of_service.length ?? 0, "{count} out of service"]
      ].filter(([count]) => count > 0).map(([count, words]) => say(words, { count }));
      area.hidden.textContent = hidden.join(" \xB7 ");
    }
  };
  function markOf(document2, painting, priority) {
    const mark = document2.createElement("span");
    mark.className = "hmi-alarm-mark";
    mark.innerHTML = painting.mark(priority);
    return mark;
  }
  function numberOf(document2, count) {
    const number = spanOf(document2, "hmi-alarm-number", String(count));
    number.setAttribute("aria-hidden", "true");
    return number;
  }
  function spanOf(document2, className, content) {
    const span = document2.createElement("span");
    span.className = className;
    span.textContent = content;
    return span;
  }
  function flag(element2, name, value) {
    if (value === void 0) element2.removeAttribute(name);
    else element2.setAttribute(name, value);
  }

  // src/hmiBuilder/drawing/format.ts
  function formatValue(value, object) {
    if (value === null || value === void 0) return "?";
    if (typeof value === "boolean") return value ? "TRUE" : "FALSE";
    if (typeof value === "string") return durationWords(value, object.decimals) ?? value;
    if (typeof value !== "number" || !Number.isFinite(value)) return String(value);
    if (object.decimals !== void 0) return localNumber(value, object.decimals, object.decimals);
    return localNumber(Number(value.toFixed(3)), 0, 3);
  }
  var DURATION = /^T#(-)?(?:(\d+)d)?(?:(\d+)h)?(?:(\d+)m(?!s))?(?:(\d+)s)?(?:(\d+)ms)?(?:(\d+)us)?(?:(\d+)ns)?$/;
  function durationWords(literal, decimals) {
    const match2 = DURATION.exec(literal);
    if (!match2 || literal === "T#" || literal === "T#-") return void 0;
    const [, minus, days, hours, minutes, seconds, millis, micros, nanos] = match2;
    if (decimals !== void 0) {
      const scale = 10 ** decimals;
      const total = Math.round(
        (Number(days ?? 0) * 86400 + Number(hours ?? 0) * 3600 + Number(minutes ?? 0) * 60 + Number(seconds ?? 0) + Number(millis ?? 0) / 1e3 + Number(micros ?? 0) / 1e6 + Number(nanos ?? 0) / 1e9) * scale
      ) / scale;
      const whole = Math.floor(total);
      const rounded = [];
      if (whole >= 86400) rounded.push(`${Math.floor(whole / 86400)} d`);
      if (whole % 86400 >= 3600) rounded.push(`${Math.floor(whole % 86400 / 3600)} h`);
      if (whole % 3600 >= 60) rounded.push(`${Math.floor(whole % 3600 / 60)} min`);
      const rest = total - Math.floor(total / 60) * 60;
      if (rest > 0 || rounded.length === 0) rounded.push(`${localNumber(rest, decimals, decimals)} s`);
      return `${minus ?? ""}${rounded.join(" ")}`;
    }
    const parts = [];
    if (days) parts.push(`${Number(days)} d`);
    if (hours) parts.push(`${Number(hours)} h`);
    if (minutes) parts.push(`${Number(minutes)} min`);
    const second = Number(seconds ?? 0) + Number(millis ?? 0) / 1e3 + Number(micros ?? 0) / 1e6 + Number(nanos ?? 0) / 1e9;
    if (second > 0 || parts.length === 0) parts.push(`${localNumber(Number(second.toFixed(3)), 0, 3)} s`);
    return `${minus ?? ""}${parts.join(" ")}`;
  }
  var NUMBER_FORMATS = /* @__PURE__ */ new Map();
  function localNumber(value, fewest, most) {
    const spoken2 = language();
    if (spoken2 === "en") return fewest === most ? value.toFixed(fewest) : value.toString();
    const key = `${spoken2}/${fewest}/${most}`;
    let format = NUMBER_FORMATS.get(key);
    if (!format) {
      format = new Intl.NumberFormat(spoken2, {
        minimumFractionDigits: fewest,
        maximumFractionDigits: most,
        useGrouping: false
      });
      NUMBER_FORMATS.set(key, format);
    }
    return format.format(value);
  }
  function timeOfDay(ms) {
    const time = new Date(ms);
    const two = (value) => String(value).padStart(2, "0");
    return `${two(time.getHours())}:${two(time.getMinutes())}:${two(time.getSeconds())}`;
  }

  // src/hmiBuilder/display/icons.ts
  var PATHS = {
    overview: "M4 4h7v7H4z M13 4h7v7h-7z M4 13h7v7H4z M13 13h7v7h-7z",
    process: "M3 7h9a4 4 0 0 1 4 4v9 M3 16h5 M16 4v3",
    trend: "M3 18l6-6 4 4 8-9 M3 21h18",
    alarm: "M6 16V11a6 6 0 0 1 12 0v5l2 2H4z M10 20a2 2 0 0 0 4 0",
    settings: "M12 8.5a3.5 3.5 0 1 0 0 7a3.5 3.5 0 1 0 0-7z M12 2v3 M12 19v3 M2 12h3 M19 12h3 M4.9 4.9l2.1 2.1 M17 17l2.1 2.1 M4.9 19.1L7 17 M17 7l2.1-2.1",
    pump: "M12 4a8 8 0 1 0 0 16a8 8 0 1 0 0-16z M9 8l7 4-7 4z",
    valve: "M3 7l9 5 9-5v10l-9-5-9 5z M12 12V4 M9 4h6",
    tank: "M5 5a7 2 0 0 1 14 0v14a7 2 0 0 1-14 0z M5 13a7 2 0 0 0 14 0",
    // The language button's globe (§14.5).
    globe: "M12 3a9 9 0 1 0 0 18a9 9 0 1 0 0-18z M3 12h18 M12 3a14 14 0 0 1 0 18 M12 3a14 14 0 0 0 0 18",
    // The menu button of a phone display (§4 item 11): three lines, and a cross while it is open.
    menu: "M4 6h16 M4 12h16 M4 18h16",
    close: "M6 6l12 12 M18 6L6 18",
    motor: "M4 7h12v10H4z M16 10h4v4h-4 M7 4v3 M13 4v3",
    heat: "M12 3c3 4 5 6 5 10a5 5 0 0 1-10 0c0-2 1-4 2-5 0 2 1 3 2 3 0-3 0-5 1-8z",
    flow: "M3 9c3-3 6 3 9 0s6 3 9 0 M3 15c3-3 6 3 9 0s6 3 9 0",
    power: "M13 2L5 14h6l-1 8 8-12h-6z",
    list: "M8 6h13 M8 12h13 M8 18h13 M3 6h1 M3 12h1 M3 18h1",
    info: "M12 3a9 9 0 1 0 0 18a9 9 0 1 0 0-18z M12 11v6 M12 7.5v.5"
  };
  function icon(document2, name) {
    const path = name === void 0 ? void 0 : PATHS[name];
    if (!path || !name) return void 0;
    const namespace = "http://www.w3.org/2000/svg";
    const svg = document2.createElementNS(namespace, "svg");
    svg.setAttribute("viewBox", "0 0 24 24");
    svg.setAttribute("width", "20");
    svg.setAttribute("height", "20");
    svg.setAttribute("aria-hidden", "true");
    svg.setAttribute("data-icon", name);
    const drawn = document2.createElementNS(namespace, "path");
    drawn.setAttribute("d", path);
    drawn.setAttribute("fill", "none");
    drawn.setAttribute("stroke", "currentColor");
    drawn.setAttribute("stroke-width", "1.7");
    drawn.setAttribute("stroke-linecap", "round");
    drawn.setAttribute("stroke-linejoin", "round");
    svg.append(drawn);
    return svg;
  }

  // src/hmiBuilder/display/shell.ts
  var TOP_BAR_HEIGHT = 56;
  var SIDE_BAR_WIDTH = 232;
  var TABS_HEIGHT = 48;
  var PHONE_BELOW = 600;
  var PHONE_SHORTER = 480;
  var PHONE_QUERY = `(max-width: ${PHONE_BELOW - 0.02}px), (max-height: ${PHONE_SHORTER - 0.02}px)`;
  function isPhone(view) {
    return view?.matchMedia?.(PHONE_QUERY).matches ?? false;
  }

  // src/hmiBuilder/display/menu.ts
  var MENU_CSS = `
.hmi-menu-button, .hmi-menubar, .hmi-scrim, .hmi-menu-pages { display: none; }
.hmi-menu { display: contents; }
@media ${PHONE_QUERY} {
  .hmi-menubar { display: flex; align-items: center; flex: none; box-sizing: border-box; height: ${TOP_BAR_HEIGHT}px; padding: 0 8px; background: var(--hmi-surface); border-bottom: 1px solid var(--hmi-border); }
  .hmi-menu-button { font: 600 14px var(--hmi-font); display: inline-flex; align-items: center; justify-content: center; grid-column: 1; grid-row: 1; justify-self: start; box-sizing: border-box; width: 44px; height: 44px; padding: 0; border-radius: 22px; border: 1px solid var(--hmi-border); background: transparent; color: var(--hmi-text); cursor: pointer; }
  .hmi-menu-button[aria-expanded="true"] { background: var(--hmi-raised); }
  .hmi-menu { display: grid; grid-template-columns: minmax(0, 1fr) auto; align-content: start; gap: 8px; position: absolute; z-index: 6; top: ${TOP_BAR_HEIGHT}px; bottom: 0; left: 0; box-sizing: border-box; width: min(320px, calc(100% - 48px)); overflow-y: auto; overscroll-behavior: contain; padding: 12px 10px 16px; background: var(--hmi-surface); border-right: 1px solid var(--hmi-border); box-shadow: 12px 0 40px rgba(0, 0, 0, 0.4); }
  .hmi-frame:not([data-menu="open"]) .hmi-menu { visibility: hidden; }
  .hmi-menu > * { grid-column: 1 / -1; min-width: 0; }
  .hmi-menu-pages { display: flex; flex-direction: column; gap: 2px; padding-bottom: 10px; margin-bottom: 2px; border-bottom: 1px solid var(--hmi-border); }
  .hmi-menu .hmi-clock { padding: 4px 12px; }
  .hmi-menu > .hmi-language { grid-column: 1; }
  .hmi-menu .hmi-language-button { box-sizing: border-box; width: 100%; justify-content: flex-start; }
  .hmi-menu > .hmi-theme-switch { justify-self: start; box-sizing: border-box; width: auto; display: inline-flex; align-items: center; gap: 8px; padding: 0 16px; }
  .hmi-menu > .hmi-theme-switch::after { content: attr(aria-label); font: 600 14px var(--hmi-font); }
  .hmi-menu > .hmi-language + .hmi-theme-switch { grid-column: 2; }
  .hmi-menu .hmi-session { max-width: 100%; box-sizing: border-box; }
  .hmi-menu .hmi-user { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .hmi-scrim { display: none; position: absolute; z-index: 5; inset: ${TOP_BAR_HEIGHT}px 0 0 0; background: rgba(0, 0, 0, 0.5); }
  .hmi-frame[data-menu="open"] .hmi-scrim { display: block; }
  .hmi-frame[data-menu="open"] .hmi-main { isolation: isolate; }
}
`;
  var built = 0;
  function buildMenu(document2, pages) {
    const drawer = document2.createElement("div");
    drawer.className = "hmi-menu";
    drawer.id = `hmi-menu-${built += 1}`;
    drawer.setAttribute("data-part", "menu");
    if (pages) drawer.append(pages);
    const button2 = document2.createElement("button");
    button2.type = "button";
    button2.className = "hmi-menu-button";
    button2.setAttribute("data-action", "menu");
    button2.setAttribute("aria-label", say("Menu"));
    button2.setAttribute("aria-expanded", "false");
    button2.setAttribute("aria-controls", drawer.id);
    showIcon(button2, false);
    return { button: button2, drawer };
  }
  function showIcon(button2, open) {
    const drawn = icon(button2.ownerDocument, open ? "close" : "menu");
    if (drawn) button2.replaceChildren(drawn);
  }
  function wireMenu(menu, parts, signal) {
    const { button: button2, drawer } = menu;
    const { frame, main } = parts;
    const document2 = frame.ownerDocument;
    const scrim = document2.createElement("div");
    scrim.className = "hmi-scrim";
    scrim.setAttribute("data-part", "menu-scrim");
    frame.append(scrim);
    const isOpen = () => frame.getAttribute("data-menu") === "open";
    const show = (open2) => {
      if (open2) frame.setAttribute("data-menu", "open");
      else frame.removeAttribute("data-menu");
      button2.setAttribute("aria-expanded", String(open2));
      main.toggleAttribute("inert", open2);
      showIcon(button2, open2);
    };
    const open = () => {
      show(true);
      const first = drawer.querySelector('a[aria-current="page"]') ?? drawer.querySelector("a[href], button");
      first?.focus({ preventScroll: true });
    };
    const close = (refocus) => {
      if (!isOpen()) return;
      show(false);
      if (refocus) button2.focus({ preventScroll: true });
    };
    button2.addEventListener("click", () => isOpen() ? close(true) : open());
    drawer.addEventListener("click", (event) => {
      if (event.target?.closest?.("a[href]")) close(false);
    });
    const outside = (event) => {
      const path = event.composedPath();
      if (isOpen() && !path.includes(drawer) && !path.includes(button2)) close(false);
    };
    const escape = (event) => {
      if (event.key === "Escape" && !event.defaultPrevented && isOpen()) close(true);
    };
    const phone = document2.defaultView?.matchMedia?.(PHONE_QUERY);
    const widened = () => {
      if (!phone?.matches) close(false);
    };
    document2.addEventListener("click", outside);
    document2.addEventListener("keydown", escape);
    phone?.addEventListener?.("change", widened);
    signal?.addEventListener(
      "abort",
      () => {
        document2.removeEventListener("click", outside);
        document2.removeEventListener("keydown", escape);
        phone?.removeEventListener?.("change", widened);
      },
      { once: true }
    );
  }

  // src/hmiBuilder/display/frame.ts
  var FRAME_CSS = `
.hmi-frame { position: fixed; inset: 0; display: flex; flex-direction: column; background: var(--hmi-page); }
.hmi-topbar { box-sizing: border-box; height: ${TOP_BAR_HEIGHT}px; flex: none; display: flex; align-items: center; gap: 18px; padding: 0 18px; background: var(--hmi-surface); border-bottom: 1px solid var(--hmi-border); font: 500 14px var(--hmi-font); color: var(--hmi-text); }
.hmi-heading { display: contents; }
.hmi-topbar .hmi-brand { order: -2; display: flex; align-items: center; gap: 10px; font: 650 17px var(--hmi-font); letter-spacing: -0.2px; white-space: nowrap; }
.hmi-topbar .hmi-brand img { height: 30px; width: auto; }
.hmi-topbar .hmi-page-title { flex: 1; text-align: center; color: var(--hmi-muted); font-weight: 600; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.hmi-topbar .hmi-spacer { flex: 1; }
.hmi-language { position: relative; }
.hmi-language-button { display: inline-flex; align-items: center; gap: 8px; height: 44px; padding: 0 14px 0 10px; border-radius: 999px; border: 1px solid var(--hmi-border); background: var(--hmi-raised); color: var(--hmi-text); font: 600 14px var(--hmi-font); cursor: pointer; }
.hmi-language-button svg { color: var(--hmi-muted); }
.hmi-language-menu { position: fixed; z-index: 30; display: flex; flex-direction: column; min-width: 200px; padding: 6px; border-radius: 14px; border: 1px solid var(--hmi-border); background: var(--hmi-surface); box-shadow: 0 16px 40px rgba(0, 0, 0, 0.35); }
.hmi-language-menu[hidden] { display: none; }
.hmi-language-menu button { min-height: 44px; padding: 0 14px; border: 0; border-radius: 10px; background: transparent; color: var(--hmi-text); font: 500 15px var(--hmi-font); text-align: left; cursor: pointer; }
.hmi-language-menu button:hover { background: var(--hmi-raised); }
.hmi-language-menu button[aria-checked="true"] { color: var(--hmi-accent); font-weight: 650; }
.hmi-corner { position: fixed; top: 68px; right: 16px; z-index: 12; display: flex; align-items: center; gap: 8px; }
.hmi-topbar .hmi-clock { font: 600 15px var(--hmi-font); font-variant-numeric: tabular-nums; color: var(--hmi-text); }
.hmi-topbar .hmi-alarms { display: flex; align-items: center; gap: 14px; min-width: 0; }
.hmi-topbar .hmi-alarm-count { display: inline-flex; align-items: center; gap: 8px; padding: 4px 12px; border-radius: 999px; border: 1px solid var(--hmi-border); color: var(--hmi-muted); font-weight: 650; white-space: nowrap; }
.hmi-topbar .hmi-alarm-count[data-priority="high"] { color: var(--hmi-alarm-high); border-color: var(--hmi-alarm-high); background: color-mix(in srgb, var(--hmi-alarm-high) 14%, transparent); }
.hmi-topbar .hmi-alarm-count[data-priority="medium"] { color: var(--hmi-alarm-medium); border-color: var(--hmi-alarm-medium); background: color-mix(in srgb, var(--hmi-alarm-medium) 14%, transparent); }
.hmi-topbar .hmi-alarm-count[data-priority="low"] { color: var(--hmi-alarm-low); border-color: var(--hmi-alarm-low); background: color-mix(in srgb, var(--hmi-alarm-low) 12%, transparent); }
.hmi-topbar .hmi-alarm-count[data-blink="true"] .hmi-alarm-mark { animation: hmi-blink 1s step-end infinite; }
.hmi-topbar [data-stale="true"] { outline: 2px dashed var(--hmi-stale); outline-offset: 2px; opacity: 0.85; }
.hmi-topbar .hmi-alarm-newest { display: inline-flex; align-items: center; gap: 8px; min-width: 0; max-width: 420px; border-radius: 6px; }
.hmi-topbar .hmi-alarm-message { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-weight: 600; color: var(--hmi-text); }
.hmi-topbar .hmi-alarm-time { color: var(--hmi-muted); font-variant-numeric: tabular-nums; }
.hmi-topbar .hmi-alarm-hidden { color: var(--hmi-muted); font-size: 13px; white-space: nowrap; }
.hmi-topbar .hmi-alarm-silence { min-width: 44px; min-height: 44px; padding: 4px 14px; border-radius: 999px; border: 1px solid var(--hmi-alarm-high); background: color-mix(in srgb, var(--hmi-alarm-high) 18%, transparent); color: var(--hmi-text); font: 650 14px var(--hmi-font); cursor: pointer; }
.hmi-topbar .hmi-alarm-silence[hidden] { display: none; }
.hmi-topbar .hmi-theme-switch { flex: none; width: 44px; height: 44px; border-radius: 22px; border: 1px solid var(--hmi-border); background: transparent; color: var(--hmi-text); font-size: 17px; line-height: 1; cursor: pointer; }
.hmi-topbar .hmi-alarm-mark { display: inline-flex; flex: none; }
.hmi-topbar .hmi-alarm-number { display: none; }
.hmi-simulation { order: -1; flex: none; display: inline-flex; align-items: center; gap: 8px; box-sizing: border-box; height: 32px; padding: 0 12px; border-radius: 999px; border: 1px solid var(--hmi-accent-3); background: color-mix(in srgb, var(--hmi-accent-3) 18%, transparent); color: var(--hmi-text); font: 750 12px var(--hmi-font); letter-spacing: 0.6px; white-space: nowrap; font-variant-numeric: tabular-nums; }
.hmi-simulation[hidden] { display: none; }
.hmi-simulation::before { content: ""; flex: none; width: 7px; height: 7px; border-radius: 50%; background: var(--hmi-accent-3); }
@media (max-width: 720px) { .hmi-simulation { gap: 6px; height: 28px; padding: 0 9px; font-size: 11px; } }

.hmi-session.hmi-session.hmi-session-inline { position: static; box-shadow: none; padding: 3px 4px 3px 12px; }
.hmi-body { flex: 1; display: flex; min-height: 0; }
.hmi-side { box-sizing: border-box; width: ${SIDE_BAR_WIDTH}px; flex: none; overflow-y: auto; padding: 14px 10px; display: flex; flex-direction: column; gap: 2px; background: var(--hmi-surface); border-right: 1px solid var(--hmi-border); }
.hmi-side[data-position="right"] { order: 2; border-right: none; border-left: 1px solid var(--hmi-border); }
.hmi-side .hmi-group, .hmi-menu-pages .hmi-group { margin: 14px 12px 6px; font: 650 11px var(--hmi-font); letter-spacing: 0.8px; text-transform: uppercase; color: var(--hmi-muted); }
.hmi-nav-item { display: flex; align-items: center; gap: 12px; min-height: 44px; padding: 0 12px; border-radius: 10px; text-decoration: none; font: 550 15px var(--hmi-font); color: var(--hmi-muted); }
.hmi-nav-item:hover { background: var(--hmi-raised); color: var(--hmi-text); }
.hmi-nav-item[aria-current="page"] { background: color-mix(in srgb, var(--hmi-accent) 14%, transparent); color: var(--hmi-accent); font-weight: 700; box-shadow: inset 3px 0 0 var(--hmi-accent); }
.hmi-tabs { box-sizing: border-box; height: ${TABS_HEIGHT}px; flex: none; display: flex; align-items: stretch; gap: 4px; padding: 0 12px; background: var(--hmi-surface); border-bottom: 1px solid var(--hmi-border); overflow-x: auto; }
.hmi-tabs .hmi-nav-item { border-radius: 0; box-shadow: none; min-height: 0; }
.hmi-tabs .hmi-nav-item[aria-current="page"] { background: transparent; box-shadow: inset 0 -3px 0 var(--hmi-accent); }
.hmi-tabs .hmi-divider { width: 1px; margin: 12px 6px; background: var(--hmi-border); }
.hmi-main { flex: 1; min-width: 0; min-height: 0; position: relative; }

/* The phone display (\xA74 item 11): the side bar and the tabs are not shown; the top bar is a row of the
   title, the alarm counter and Silence, with the simulation badge, the newest alarm and the note on
   hidden alarms in rows under it; its clock, language button, day or night button and session are in
   the menu's drawer. */
@media ${PHONE_QUERY} {
  .hmi-side, .hmi-tabs { display: none; }
  .hmi-topbar { display: grid; grid-template-columns: 52px minmax(0, 1fr) auto auto; grid-template-rows: ${TOP_BAR_HEIGHT}px; grid-auto-rows: auto; align-items: center; gap: 0; height: auto; padding: 0 8px; }
  .hmi-heading { display: flex; flex-direction: column; justify-content: center; grid-column: 2; grid-row: 1; min-width: 0; }
  .hmi-topbar .hmi-brand { order: 0; min-width: 0; font-size: 16px; line-height: 20px; }
  .hmi-topbar .hmi-brand img { height: 24px; }
  .hmi-topbar .hmi-brand span { min-width: 0; overflow: hidden; text-overflow: ellipsis; }
  .hmi-topbar .hmi-page-title { flex: none; text-align: left; font-size: 13px; line-height: 16px; }
  .hmi-topbar .hmi-spacer { display: none; }
  .hmi-simulation { order: 0; grid-column: 2 / -1; grid-row: 2; justify-self: start; margin-bottom: 8px; }
  .hmi-topbar .hmi-alarms { display: contents; }
  .hmi-topbar .hmi-alarm-count { grid-column: 3; grid-row: 1; gap: 6px; padding: 4px 10px; }
  .hmi-topbar .hmi-alarm-count[data-count] .hmi-alarm-label { position: absolute; width: 1px; height: 1px; overflow: hidden; clip-path: inset(50%); white-space: nowrap; }
  .hmi-topbar .hmi-alarm-count[data-count] .hmi-alarm-number { display: inline; }
  .hmi-topbar .hmi-alarm-silence { grid-column: 4; grid-row: 1; margin-left: 8px; }
  .hmi-topbar .hmi-alarm-newest { grid-column: 2 / -1; grid-row: 3; max-width: none; padding-bottom: 8px; }
  .hmi-topbar .hmi-alarm-hidden { grid-column: 2 / -1; grid-row: 4; padding-bottom: 8px; }
  .hmi-topbar .hmi-alarm-newest:empty, .hmi-topbar .hmi-alarm-hidden:empty { display: none; }
  .hmi-language-menu { left: 8px !important; right: 8px !important; min-width: 0; max-height: var(--hmi-language-room, 70vh); overflow-y: auto; }
  .hmi-corner { flex-wrap: wrap; justify-content: flex-end; max-width: calc(100vw - 32px); }
}
${MENU_CSS}`;
  function buildFrame(container, data, pageName, pageTitle, language2, asset = assetUrl, signal) {
    const document2 = container.ownerDocument;
    const frame = document2.createElement("div");
    frame.className = "hmi-frame";
    const topBar = data.screen?.top_bar;
    if (topBar) container.classList.add("hmi-with-top-bar");
    const menu = buildMenu(document2, buildNavigation(document2, data, pageName, true));
    const bar = topBar ? buildTopBar(document2, topBar, pageTitle, menu, language2, container, asset, signal) : void 0;
    if (bar) frame.append(bar.element);
    else if (menu.drawer.firstChild) {
      const strip = document2.createElement("div");
      strip.className = "hmi-menubar";
      strip.append(menu.button, menu.drawer);
      frame.append(strip);
    }
    const body = document2.createElement("div");
    body.className = "hmi-body";
    const main = document2.createElement("main");
    main.className = "hmi-main";
    const navigation = buildNavigation(document2, data, pageName);
    if (navigation?.getAttribute("data-style") === "tabs") frame.append(navigation);
    else if (navigation) body.append(navigation);
    body.append(main);
    frame.append(body);
    const simulation = bar?.simulation ?? buildSimulation(document2);
    if (!bar) {
      const corner = document2.createElement("div");
      corner.className = "hmi-corner";
      corner.append(simulation);
      if (language2) corner.append(buildLanguage(document2, language2, container, signal));
      frame.append(corner);
    }
    container.append(frame);
    if (bar || menu.drawer.firstChild) wireMenu(menu, { frame, main }, signal);
    const clock = bar?.clock;
    const tick = (nowMs) => {
      if (clock) clock.textContent = timeOfDay(nowMs);
    };
    return { main, sessionSlot: bar?.sessionSlot, tick, alarms: bar?.alarms, topBar: bar?.element, simulation };
  }
  function buildTopBar(document2, model, pageTitle, menu, language2, layer, asset = assetUrl, signal) {
    const bar = document2.createElement("header");
    bar.className = "hmi-topbar";
    bar.setAttribute("data-part", "top-bar");
    bar.append(menu.button);
    const brand = document2.createElement("div");
    brand.className = "hmi-brand";
    if (model.logo) {
      const logo = document2.createElement("img");
      logo.src = asset(model.logo);
      logo.alt = "";
      brand.append(logo);
    }
    const title = document2.createElement("span");
    title.textContent = translate(model.title);
    brand.append(title);
    const heading = document2.createElement("div");
    heading.className = "hmi-heading";
    heading.append(brand);
    if (model.page_title) {
      const page = document2.createElement("div");
      page.className = "hmi-page-title";
      page.setAttribute("data-part", "page-title");
      page.textContent = pageTitle;
      heading.append(page);
    } else {
      const spacer = document2.createElement("div");
      spacer.className = "hmi-spacer";
      heading.append(spacer);
    }
    bar.append(heading);
    const simulation = buildSimulation(document2);
    bar.append(simulation);
    let alarms;
    if (model.alarms) {
      const area = document2.createElement("div");
      area.className = "hmi-alarms";
      area.setAttribute("data-part", "alarms");
      const part = (name, className) => {
        const element2 = document2.createElement("div");
        element2.className = className;
        element2.setAttribute("data-part", name);
        area.append(element2);
        return element2;
      };
      const silence = document2.createElement("button");
      silence.type = "button";
      silence.className = "hmi-alarm-silence";
      silence.setAttribute("data-action", "silence");
      silence.textContent = say("Silence");
      silence.hidden = true;
      alarms = {
        count: part("alarm-count", "hmi-alarm-count"),
        newest: part("alarm-newest", "hmi-alarm-newest"),
        hidden: part("alarm-hidden", "hmi-alarm-hidden"),
        silence
      };
      area.insertBefore(silence, alarms.newest);
      alarms.count.textContent = say("No alarms");
      bar.append(area);
    }
    let clock;
    if (model.clock) {
      clock = document2.createElement("div");
      clock.className = "hmi-clock";
      clock.setAttribute("data-part", "clock");
      menu.drawer.append(clock);
    }
    if (language2 && layer) menu.drawer.append(buildLanguage(document2, language2, layer, signal));
    const sessionSlot = document2.createElement("div");
    sessionSlot.className = "hmi-session-slot";
    menu.drawer.append(sessionSlot);
    bar.append(menu.drawer);
    return { element: bar, clock, sessionSlot, alarms, simulation };
  }
  function buildSimulation(document2) {
    const badge = document2.createElement("div");
    badge.className = "hmi-simulation";
    badge.setAttribute("data-part", "simulation");
    badge.hidden = true;
    const label = document2.createElement("span");
    label.textContent = say("SIMULATION");
    const speed = document2.createElement("span");
    speed.setAttribute("data-part", "simulation-speed");
    speed.hidden = true;
    badge.append(label, " ", speed);
    return badge;
  }
  function showSimulation(badge, status) {
    badge.hidden = status?.enabled !== true;
    const text2 = status?.enabled === true ? simulationSpeed(status) : "";
    const speed = badge.querySelector('[data-part="simulation-speed"]');
    if (!speed) return;
    speed.textContent = text2;
    speed.hidden = text2 === "";
  }
  function simulationSpeed(status) {
    const configured = status.speed_configured;
    if (typeof configured !== "number") return "";
    const achieved = status.speed_achieved;
    if (typeof achieved === "string") {
      return say("{achieved} of {configured}", { achieved: `\xD7${achieved}`, configured: `\xD7${configured}` });
    }
    return `\xD7${configured}`;
  }
  function buildLanguage(document2, choice, layer, signal) {
    const box = document2.createElement("div");
    box.className = "hmi-language";
    box.setAttribute("data-part", "language");
    const button2 = document2.createElement("button");
    button2.type = "button";
    button2.className = "hmi-language-button";
    button2.setAttribute("data-action", "language");
    button2.setAttribute("aria-haspopup", "menu");
    button2.setAttribute("aria-expanded", "false");
    button2.setAttribute("aria-label", say("Language"));
    const globe = icon(document2, "globe");
    if (globe) button2.append(globe);
    const name = document2.createElement("span");
    name.textContent = choice.languages.find((entry) => entry.tag === choice.current)?.name ?? choice.current;
    button2.append(name);
    const menu = document2.createElement("div");
    menu.className = "hmi-language-menu";
    menu.setAttribute("data-part", "language-menu");
    menu.setAttribute("role", "menu");
    menu.hidden = true;
    for (const entry of choice.languages) {
      const item = document2.createElement("button");
      item.type = "button";
      item.setAttribute("role", "menuitemradio");
      item.setAttribute("data-language", entry.tag);
      item.setAttribute("aria-checked", String(entry.tag === choice.current));
      item.setAttribute("lang", entry.tag);
      item.textContent = entry.name;
      item.addEventListener("click", () => {
        menu.hidden = true;
        if (entry.tag !== choice.current) choice.choose(entry.tag);
      });
      menu.append(item);
    }
    const show = (open) => {
      if (open) {
        const at = button2.getBoundingClientRect();
        const width = document2.defaultView?.innerWidth ?? at.right;
        menu.style.top = `${Math.round(at.bottom + 6)}px`;
        menu.style.right = `${Math.max(8, Math.round(width - at.right))}px`;
        menu.style.setProperty(
          "--hmi-language-room",
          `${Math.max(88, (document2.defaultView?.innerHeight ?? 0) - at.bottom - 14)}px`
        );
      }
      menu.hidden = !open;
      button2.setAttribute("aria-expanded", String(open));
    };
    button2.addEventListener("click", () => show(menu.hidden !== false));
    const outside = (event) => {
      const target = event.target;
      if (!menu.hidden && target && !menu.contains(target) && !button2.contains(target)) show(false);
    };
    const escape = (event) => {
      if (event.key !== "Escape" || menu.hidden) return;
      event.preventDefault();
      show(false);
    };
    document2.addEventListener("click", outside);
    document2.addEventListener("keydown", escape);
    signal?.addEventListener(
      "abort",
      () => {
        document2.removeEventListener("click", outside);
        document2.removeEventListener("keydown", escape);
      },
      { once: true }
    );
    box.append(button2);
    layer.append(menu);
    return box;
  }
  function buildNavigation(document2, data, pageName, drawer = false) {
    const style = data.screen?.navigation?.style ?? "side";
    const entries = data.navigation ?? [];
    if (style === "none" || entries.length < 2) return void 0;
    const ordered = [...entries.filter((entry) => !entry.group), ...entries.filter((entry) => entry.group)];
    const form = drawer ? "side" : style;
    const navigation = document2.createElement("nav");
    navigation.className = drawer ? "hmi-menu-pages" : form === "tabs" ? "hmi-tabs" : "hmi-side";
    navigation.setAttribute("data-part", drawer ? "menu-pages" : "navigation");
    if (!drawer) {
      navigation.setAttribute("data-style", style);
      navigation.setAttribute("data-position", data.screen?.navigation?.position ?? "left");
    }
    navigation.setAttribute("aria-label", say("Pages"));
    let group;
    for (const entry of ordered) {
      if (entry.group !== group) {
        group = entry.group;
        navigation.append(groupMark(document2, form, group, drawer));
      }
      navigation.append(link(document2, entry, entry.name === pageName));
    }
    return navigation;
  }
  function groupMark(document2, style, group, drawer) {
    const mark = document2.createElement("div");
    if (style === "tabs") {
      mark.className = "hmi-divider";
    } else {
      mark.className = "hmi-group";
      mark.setAttribute("data-part", drawer ? "menu-group" : "group");
      mark.textContent = group !== void 0 ? translate(group) : "";
    }
    return mark;
  }
  function link(document2, entry, current2) {
    const anchor = document2.createElement("a");
    anchor.className = "hmi-nav-item";
    anchor.href = `/hmi/${encodeURIComponent(entry.name)}`;
    if (current2) anchor.setAttribute("aria-current", "page");
    const drawn = icon(document2, entry.icon);
    if (drawn) anchor.append(drawn);
    const title = document2.createElement("span");
    title.textContent = translate(entry.title);
    anchor.append(title);
    return anchor;
  }
  function assetUrl(path) {
    return path.startsWith("hmi/assets/") ? `/hmi/project-assets/${path.slice("hmi/assets/".length)}` : path;
  }

  // src/hmiBuilder/display/liveValues.ts
  var MAX_SAMPLES = 2e4;
  var LONG_SPAN_MS = 6e5;
  var LiveValueStore = class {
    constructor(options = {}) {
      this.values = /* @__PURE__ */ new Map();
      this.history = /* @__PURE__ */ new Map();
      /** The paths the running program does not have, from the newest update (§16.3). */
      this.missing = [];
      this.trendSpansMs = options.trendSpansMs ?? {};
    }
    receive(message, atMs) {
      this.disconnectedAtMs = void 0;
      if (message.stale_ms !== void 0) this.staleLimitMs = message.stale_ms;
      if (message.cycle === void 0 || message.values === void 0) return;
      this.lastMessageMs = atMs;
      if (message.missing !== void 0) this.missing = message.missing;
      const advanced = this.cycle === void 0 || message.cycle !== this.cycle;
      this.cycle = message.cycle;
      if (advanced) this.lastAdvanceMs = atMs;
      for (const [path, wire] of Object.entries(message.values)) this.values.set(path, wire);
      if (!advanced) return;
      for (const path of Object.keys(this.trendSpansMs)) {
        const wire = this.values.get(path);
        if (wire !== void 0) this.sample(path, wire, atMs);
      }
    }
    disconnected(atMs) {
      this.disconnectedAtMs = atMs;
    }
    frame(nowMs) {
      const staleMs = this.staleness(nowMs);
      const values = {};
      for (const [path, wire] of this.values) {
        if (wire === null) {
          values[path] = { value: null, state: "unknown" };
          continue;
        }
        const age = Math.max(staleMs ?? -1, wire.staleMs ?? -1);
        values[path] = {
          value: wire.value,
          state: "confirmed",
          ...wire.presentation ? { presentation: wire.presentation } : {},
          ...wire.lowerBounds ? { lowerBounds: wire.lowerBounds } : {},
          ...age >= 0 ? { staleMs: age } : {}
        };
      }
      return { values, history: Object.fromEntries(this.history), nowMs, missing: this.missing };
    }
    /** Whether the stream is closed or its updates are stale (§5.3, item 2), as alarms show it. */
    isStale(nowMs) {
      return this.disconnectedAtMs !== void 0 || this.staleness(nowMs) !== void 0;
    }
    /** The age of the values when they count as stale, otherwise undefined: the stream is closed, or
     * the cycle count has not advanced or no message has arrived for the runtime's limit (§11.1). */
    staleness(nowMs) {
      if (this.lastAdvanceMs === void 0 || this.lastMessageMs === void 0) return void 0;
      const limit = this.staleLimitMs;
      const stalled = limit !== void 0 && (nowMs - this.lastAdvanceMs > limit || nowMs - this.lastMessageMs > limit);
      return this.disconnectedAtMs !== void 0 || stalled ? nowMs - this.lastAdvanceMs : void 0;
    }
    /**
     * Takes a trend path's samples from the runtime's historian (§5.7, item 1): those older than
     * the samples the stream already gave, then the span rule as for the stream's own samples.
     */
    seed(path, samples) {
      const spanMs = this.trendSpansMs[path];
      if (spanMs === void 0) return;
      const known = this.history.get(path) ?? [];
      const first = known[0]?.[0] ?? Number.POSITIVE_INFINITY;
      const older = samples.filter(([time, value]) => Number.isFinite(time) && Number.isFinite(value) && time < first);
      const merged = [...older, ...known];
      const newest = merged[merged.length - 1]?.[0] ?? 0;
      while (merged.length > 1 && (merged[1][0] < newest - spanMs || merged.length > MAX_SAMPLES)) merged.shift();
      this.history.set(path, merged);
    }
    /** A trend now shows `spanMs` of a path (§5.9 item 1): its samples are kept that long. */
    widen(path, spanMs) {
      this.trendSpansMs[path] = Math.max(this.trendSpansMs[path] ?? 0, spanMs);
    }
    /** Keeps a new sample of a trend path, inside its span plus the newest older sample, so the
     * trend can find the value at its left edge. Over a long span, one sample a second is kept. */
    sample(path, wire, atMs) {
      const spanMs = this.trendSpansMs[path];
      if (spanMs === void 0 || wire === null) return;
      const value = typeof wire.value === "boolean" ? Number(wire.value) : wire.value;
      if (typeof value !== "number" || !Number.isFinite(value)) return;
      const samples = this.history.get(path) ?? [];
      const last = samples[samples.length - 1];
      if (spanMs > LONG_SPAN_MS && last && Math.floor(last[0] / 1e3) === Math.floor(atMs / 1e3)) samples.pop();
      samples.push([atMs, value]);
      while (samples.length > 1 && (samples[1][0] < atMs - spanMs || samples.length > MAX_SAMPLES)) samples.shift();
      this.history.set(path, samples);
    }
  };
  var HISTORY_PATHS = 16;
  async function loadHistory(fetchJson, spansMs, store) {
    const paths = Object.keys(spansMs);
    if (paths.length === 0) return;
    const span = Math.min(86400, Math.max(1, Math.ceil(Math.max(...Object.values(spansMs)) / 1e3)));
    for (let start2 = 0; start2 < paths.length; start2 += HISTORY_PATHS) {
      const chunk = paths.slice(start2, start2 + HISTORY_PATHS);
      const query = chunk.map((path) => `path=${encodeURIComponent(path)}`).join("&");
      try {
        const answer = await fetchJson(`/api/hmi/history?${query}&span=${span}`);
        const body = answer.body;
        if (answer.status !== 200 || !body?.samples) continue;
        for (const path of chunk) store.seed(path, body.samples[path] ?? []);
      } catch {
      }
    }
  }

  // src/hmiBuilder/drawing/svg.ts
  function el(tag, attrs = {}, children = []) {
    const clean = {};
    for (const [name, value] of Object.entries(attrs)) {
      if (value !== void 0) clean[name] = String(value);
    }
    return { tag, attrs: clean, children };
  }
  function text(content, attrs = {}) {
    return { ...el("text", attrs), text: content };
  }

  // src/hmiBuilder/drawing/parts.ts
  var UNKNOWN_HATCH = "hmi-unknown-hatch";
  var ACCENT_UP = "url(#hmi-accent-y)";
  function token(name) {
    return `var(--hmi-${name})`;
  }

  // src/hmiBuilder/drawing/alarms.ts
  var NAMES = { high: "High", medium: "Medium", low: "Low" };
  function alarmPriority(value) {
    return value === "high" || value === "medium" ? value : "low";
  }
  function priorityName(priority) {
    return say(NAMES[priority]);
  }
  var STATES = {
    ActiveUnacknowledged: "Unacknowledged",
    ActiveAcknowledged: "Acknowledged",
    ClearedUnacknowledged: "Cleared, unacknowledged",
    Normal: "Normal"
  };
  function stateName(state5) {
    const word = STATES[state5];
    return word ? say(word) : state5;
  }
  var HIDDEN = { shelved: "Shelved", suppressed: "Suppressed", out_of_service: "Out of service" };
  function rowStateName(row, tab) {
    const hidden = HIDDEN[tab];
    return hidden ? say(row.active ? "{state}, condition active" : "{state}, condition clear", { state: say(hidden) }) : stateName(row.state);
  }

  // src/hmiBuilder/drawing/valueFormats.ts
  function formatPath(path) {
    return path.replace(/[A-Z]/g, (letter) => letter.toLowerCase());
  }
  function withValueFormat(object, frame, property = "value") {
    const binding = object.bind[property];
    if (!binding) return object;
    const format = frame.formats?.[formatPath(binding.path)];
    const equipment = frame.values?.[binding.path]?.presentation;
    const unit = object.unit ?? binding.unit ?? equipment?.unit ?? format?.unit;
    const decimals = object.decimals ?? format?.decimals;
    const range = object.type === "bar" || object.type === "gauge" ? equipment?.range : void 0;
    const min = object.min ?? range?.[0], max = object.max ?? range?.[1];
    if (unit === object.unit && decimals === object.decimals && min === object.min && max === object.max) return object;
    return {
      ...object,
      ...unit !== void 0 ? { unit } : {},
      ...decimals !== void 0 ? { decimals } : {},
      ...min !== void 0 ? { min } : {},
      ...max !== void 0 ? { max } : {}
    };
  }

  // src/hmiBuilder/drawing/values.ts
  var UNKNOWN = { value: null, state: "unknown" };
  function withQuality(value, quality) {
    value = value ?? UNKNOWN;
    if (!quality || quality.state === "unknown" || quality.staleMs !== void 0) return { ...value, state: "unknown" };
    const status = String(quality.value).toLowerCase();
    if (status === "true" || status === "good") return value;
    if (status === "uncertain") return { ...value, state: "estimated" };
    return { ...value, state: "unknown" };
  }
  function isOn(value) {
    if (typeof value === "boolean") return value;
    if (typeof value === "number") return value !== 0;
    if (typeof value === "string") return !["", "0", "false", "off"].includes(value.trim().toLowerCase());
    return false;
  }

  // src/hmiBuilder/drawing/components/trend.ts
  var LIMITS = ["high-limit", "low-limit"];
  var NOT_PENS = [...LIMITS, "visible"];

  // src/hmiBuilder/display/trendActions.ts
  var SHORTEST_MS = 1e4;
  var LONGEST_MS = 864e5;
  var TrendActions = class {
    constructor(model, store, fetchJson, surface, now, views = {}, download, expand) {
      this.model = model;
      this.store = store;
      this.fetchJson = fetchJson;
      this.surface = surface;
      this.now = now;
      this.views = views;
      this.download = download;
      this.expand = expand;
    }
    /** A press on a trend: on the plot it starts a box, on the time row a pan; whether it was one. */
    press(objectId, at, target) {
      const drawn = this.drawn(objectId);
      if (!drawn) return false;
      if (target?.closest('[data-part="trend-time"]')) {
        this.gesture = { kind: "pan", objectId, drawn, fromX: at.x };
        return true;
      }
      const { plot } = drawn;
      if (at.x < plot.x || at.x > plot.x + plot.width || at.y < plot.y || at.y > plot.y + plot.height) return false;
      const time = timeAt(drawn, at.x);
      this.gesture = { kind: "box", objectId, drawn };
      this.views[objectId] = { ...this.views[objectId], box: { fromMs: time, toMs: time } };
      return true;
    }
    /** The pointer moved; whether a gesture follows it. */
    drag(at) {
      const gesture = this.gesture;
      if (!gesture) return false;
      const view = this.views[gesture.objectId] ?? {};
      if (gesture.kind === "box" && view.box) {
        this.views[gesture.objectId] = { ...view, box: { ...view.box, toMs: timeAt(gesture.drawn, at.x) } };
      } else if (gesture.kind === "pan") {
        const { drawn } = gesture;
        const span = drawn.end - drawn.start;
        this.window(gesture.objectId, span, drawn.end - (at.x - gesture.fromX) / drawn.plot.width * span);
      }
      return true;
    }
    /** The pointer was released: a box wide enough zooms into its period. */
    release(at) {
      const gesture = this.gesture;
      this.gesture = void 0;
      if (!gesture) return false;
      if (gesture.kind === "box") {
        const { box, ...view } = this.views[gesture.objectId] ?? {};
        this.views[gesture.objectId] = view;
        const to = timeAt(gesture.drawn, at.x);
        const from = box?.fromMs ?? to;
        if (Math.abs(to - from) * 100 >= gesture.drawn.end - gesture.drawn.start)
          this.window(gesture.objectId, Math.abs(to - from), Math.max(from, to));
        else this.views[gesture.objectId] = { ...this.views[gesture.objectId], cursorMs: to };
      }
      return true;
    }
    /** The pointer over a trend's plot puts the cursor there; off the plot the cursor goes. Whether
     * a cursor moved. */
    hover(objectId, at) {
      if (this.gesture) return false;
      let changed = false;
      for (const [id, view2] of Object.entries(this.views)) {
        if (id !== objectId && view2.cursorMs !== void 0) {
          const { cursorMs: _gone, ...rest } = view2;
          this.views[id] = rest;
          changed = true;
        }
      }
      const drawn = objectId ? this.drawn(objectId) : void 0;
      if (!objectId || !drawn) return changed;
      const { plot } = drawn;
      const inside = at.x >= plot.x && at.x <= plot.x + plot.width && at.y >= plot.y && at.y <= plot.y + plot.height;
      const view = this.views[objectId] ?? {};
      if (inside) this.views[objectId] = { ...view, cursorMs: timeAt(drawn, at.x) };
      else if (view.cursorMs !== void 0) {
        const { cursorMs: _gone, ...rest } = view;
        this.views[objectId] = rest;
      } else return changed;
      return true;
    }
    /** The wheel over a trend's plot zooms its time axis at the pointer; whether it did. */
    wheel(objectId, at, deltaY) {
      const drawn = this.drawn(objectId);
      if (!drawn || deltaY === 0) return false;
      const { plot } = drawn;
      if (at.x < plot.x || at.x > plot.x + plot.width || at.y < plot.y || at.y > plot.y + plot.height) return false;
      const span = drawn.end - drawn.start;
      const time = timeAt(drawn, at.x);
      const share = (time - drawn.start) / span;
      const next = Math.min(LONGEST_MS, Math.max(SHORTEST_MS, Math.round(span * (deltaY < 0 ? 0.8 : 1.25))));
      this.window(objectId, next, time - share * next + next);
      return true;
    }
    /** The visible window as CSV, which the runtime writes from its trend history (§5.9 item 1,
     * decided by the owner on 1 November 2026): the page names the window and the pens it shows, in
     * their order, and saves the file the runtime answers. */
    async export(objectId) {
      const object = this.model().object.find((candidate) => candidate.id === objectId);
      const drawn = this.drawn(objectId);
      if (!object || !drawn || !this.download) return;
      const hidden = this.views[objectId]?.hidden ?? [];
      const pens = Object.entries(object.bind).filter(([name]) => !NOT_PENS.includes(name) && !hidden.includes(name)).sort(([first], [second]) => first < second ? -1 : first > second ? 1 : 0);
      const query = [
        `object=${encodeURIComponent(objectId)}`,
        `from=${Math.floor(drawn.start)}`,
        `to=${Math.ceil(drawn.end)}`,
        ...pens.flatMap(([name, binding]) => [
          `pen=${encodeURIComponent(name)}`,
          `path=${encodeURIComponent(binding.path)}`
        ])
      ].join("&");
      const answer = await this.fetchJson(`/api/hmi/history/export?${query}`);
      const file = answer.body;
      if (answer.status === 200 && typeof file?.name === "string" && typeof file.csv === "string") {
        this.download(file.name, file.csv);
      }
    }
    /** Shows `spanMs` ending at `endMs`: live when it reaches now, else paused there. */
    window(objectId, spanMs, endMs) {
      const { endMs: _paused, ...view } = this.views[objectId] ?? {};
      const end = Math.round(endMs);
      this.views[objectId] = end >= this.now() ? { ...view, spanMs } : { ...view, spanMs, endMs: end };
      if (spanMs > (view.spanMs ?? 0)) void this.fill(objectId, spanMs);
    }
    /** The trend's plot on the page and its window, as last drawn. */
    drawn(objectId) {
      const object = this.model().object.find((candidate) => candidate.id === objectId && candidate.type === "trend");
      const group = this.surface.querySelector(`[data-object=${JSON.stringify(objectId)}]`);
      const trend = group?.matches(".hmi-trend") ? group : group?.querySelector(".hmi-trend");
      const plot = trend?.querySelector('[data-part="plot"]');
      if (!object || !trend || !plot) return void 0;
      const number = (element2, name) => Number(element2.getAttribute(name));
      return {
        plot: {
          x: object.at[0] + number(plot, "x"),
          y: object.at[1] + number(plot, "y"),
          width: number(plot, "width") || 1,
          height: number(plot, "height") || 1
        },
        start: number(trend, "data-window-start"),
        end: number(trend, "data-window-end")
      };
    }
    /** A click on one of a trend's chips; whether it was one. `redraw` shows the change. */
    click(clicked, objectId, redraw) {
      if (!clicked || !objectId) return false;
      const range = clicked.closest("[data-trend-range]")?.getAttribute("data-trend-range");
      if (range) {
        const spanMs = Number(range) * 1e3;
        this.views[objectId] = { ...this.views[objectId], spanMs };
        void this.fill(objectId, spanMs).then(redraw);
        redraw();
        return true;
      }
      const pen = clicked.closest('[data-part="legend"][data-pen]')?.getAttribute("data-pen");
      if (pen) {
        const hidden = this.views[objectId]?.hidden ?? [];
        this.views[objectId] = {
          ...this.views[objectId],
          hidden: hidden.includes(pen) ? hidden.filter((name) => name !== pen) : [...hidden, pen]
        };
        redraw();
        return true;
      }
      if (clicked.closest('[data-trend-action="export"]')) {
        void this.export(objectId);
        return true;
      }
      if (clicked.closest('[data-trend-action="expand"]')) {
        this.expand?.(objectId);
        return true;
      }
      if (clicked.closest('[data-trend-action="live"]')) {
        const { endMs: _paused, ...live } = this.views[objectId] ?? {};
        this.views[objectId] = live;
        redraw();
        return true;
      }
      return false;
    }
    /** The trend's pens keep `spanMs` of samples, filled from the runtime's history. */
    async fill(objectId, spanMs) {
      const object = this.model().object.find((candidate) => candidate.id === objectId);
      if (!object) return;
      const spans = {};
      for (const [name, binding] of Object.entries(object.bind)) {
        if (NOT_PENS.includes(name)) continue;
        this.store.widen(binding.path, spanMs);
        spans[binding.path] = spanMs;
      }
      await loadHistory(this.fetchJson, spans, this.store);
    }
  };
  function timeAt(drawn, x) {
    const share = Math.min(1, Math.max(0, (x - drawn.plot.x) / drawn.plot.width));
    return Math.round(drawn.start + share * (drawn.end - drawn.start));
  }
  var TREND_CSS = `
.hmi-trend-expanded { position: fixed; inset: 0; z-index: 25; padding: 16px; background: var(--hmi-page); }
.hmi-trend-expanded .hmi-trend-surface { width: 100%; height: 100%; }
.hmi-trend-expanded .hmi-trend-surface > svg { width: 100%; height: 100%; }
.hmi-trend-expanded .hmi-trend-close { position: absolute; top: 20px; right: 24px; z-index: 1; width: 40px; height: 40px; border-radius: 20px; border: 1px solid var(--hmi-border); background: var(--hmi-raised); color: var(--hmi-text); font: 600 18px var(--hmi-font); cursor: pointer; }
@media ${PHONE_QUERY} {
  .hmi-trend-expanded { padding: 60px 8px 8px; }
  .hmi-trend-expanded .hmi-trend-close { top: 8px; right: 8px; width: 44px; height: 44px; }
}
`;

  // src/hmiBuilder/display/motionLayer.ts
  var SVG_NAMESPACE2 = "http://www.w3.org/2000/svg";
  var TURNING = ".hmi-spin";
  var MOTION_LAYER_CSS = `.hmi-surface { position: relative; }
[data-motion-layer] { position: absolute; left: 0; top: 0; width: 0; height: 0; overflow: visible; pointer-events: none; }
[data-motion-layer] > svg { position: absolute; overflow: visible; will-change: transform; }
[data-moved] { visibility: hidden; animation: none; }`;
  function measured(part) {
    const graphic = part;
    if (typeof graphic.getBBox !== "function" || typeof graphic.getCTM !== "function") return void 0;
    const box = graphic.getBBox();
    const root = graphic.closest("svg.hmi-page");
    const screen = graphic.getScreenCTM?.();
    const rootScreen = root?.getScreenCTM?.();
    const rootViewport = root?.getCTM?.();
    const matrix = screen && rootScreen && rootViewport ? rootViewport.multiply(rootScreen.inverse()).multiply(screen) : graphic.getCTM();
    if (!matrix || !(box.width > 0) || !(box.height > 0)) return void 0;
    return {
      box: { x: box.x, y: box.y, width: box.width, height: box.height },
      matrix: { a: matrix.a, b: matrix.b, c: matrix.c, d: matrix.d, e: matrix.e, f: matrix.f }
    };
  }
  var MotionLayer = class {
    constructor(surface, measure = measured) {
      this.surface = surface;
      this.measure = measure;
      this.lifted = /* @__PURE__ */ new Map();
    }
    /** After each drawing of the page: an element for each turning part, the stopped ones given back. */
    sync() {
      const page = this.surface.querySelector("svg.hmi-page");
      const turning2 = new Set(page ? Array.from(page.querySelectorAll(TURNING)) : []);
      for (const [part, lifted] of this.lifted) {
        if (turning2.has(part) && part.isConnected) continue;
        this.giveBack(part, lifted);
      }
      for (const part of turning2) {
        const place = placeOf(part);
        const known = this.lifted.get(part);
        if (known && known.place === place) {
          if (known.drawing !== part.innerHTML) {
            copyDrawing(known.element, part);
            known.drawing = part.innerHTML;
          }
          continue;
        }
        const placement = this.measure(part);
        if (!placement) {
          if (known) this.giveBack(part, known);
          continue;
        }
        const element2 = known?.element ?? this.created(part);
        copyDrawing(element2, part);
        position(element2, part, placement);
        this.lifted.set(part, { element: element2, drawing: part.innerHTML, place });
        part.setAttribute("data-moved", "");
      }
    }
    giveBack(part, lifted) {
      lifted.element.remove();
      part.removeAttribute("data-moved");
      this.lifted.delete(part);
    }
    created(part) {
      const document2 = this.surface.ownerDocument;
      if (!this.layer?.isConnected) {
        this.layer = document2.createElement("div");
        this.layer.setAttribute("data-motion-layer", "");
        this.surface.append(this.layer);
      }
      const element2 = document2.createElementNS(SVG_NAMESPACE2, "svg");
      element2.setAttribute("class", "hmi-spin");
      element2.setAttribute("data-motion", part.closest("[data-object]")?.getAttribute("data-object") ?? "");
      element2.append(document2.createElementNS(SVG_NAMESPACE2, "g"));
      this.layer.append(element2);
      return element2;
    }
  };
  function placeOf(part) {
    const transforms = [];
    for (let node = part.parentElement; node; node = node.parentElement) {
      transforms.push(node.getAttribute("transform") ?? "");
      if (node.tagName.toLowerCase() === "svg") {
        transforms.push(
          ...["x", "y", "width", "height", "viewBox", "preserveAspectRatio"].map(
            (name) => node.getAttribute(name) ?? ""
          )
        );
      }
      if (node.matches("svg.hmi-page")) break;
    }
    return transforms.join("|");
  }
  function copyDrawing(element2, part) {
    const turned2 = element2.firstElementChild;
    if (!turned2) return;
    turned2.replaceChildren(...Array.from(part.childNodes, (node) => node.cloneNode(true)));
  }
  function position(element2, part, { box, matrix: m }) {
    const centreX = box.x + box.width / 2;
    const centreY = box.y + box.height / 2;
    const x = m.a * centreX + m.c * centreY + m.e;
    const y = m.b * centreX + m.d * centreY + m.f;
    const scale = Math.hypot(m.a, m.b);
    const angle = Math.atan2(m.b, m.a) * 180 / Math.PI;
    const width = box.width * scale;
    const height = box.height * scale;
    element2.setAttribute("viewBox", `${box.x} ${box.y} ${box.width} ${box.height}`);
    element2.style.left = `${round(x - width / 2)}px`;
    element2.style.top = `${round(y - height / 2)}px`;
    element2.style.width = `${round(width)}px`;
    element2.style.height = `${round(height)}px`;
    const delay = /animation-delay:\s*([^;]+)/.exec(part.getAttribute("style") ?? "")?.[1]?.trim();
    if (delay) element2.style.animationDelay = delay;
    const turned2 = element2.firstElementChild;
    if (!turned2) return;
    if (Math.abs(angle) > 0.01) turned2.setAttribute("transform", `rotate(${round(angle)} ${centreX} ${centreY})`);
    else turned2.removeAttribute("transform");
  }
  function round(value) {
    return Math.round(value * 100) / 100;
  }

  // src/hmiBuilder/display/equipmentNavigation.ts
  function match(object, equipment) {
    if (object.instance === equipment || object.click?.instance === equipment) return 2;
    if (Object.values(object.bind).some((binding) => binding.path.startsWith(`${equipment}.`)))
      return object.click?.faceplate ? 2 : 1;
    return 0;
  }
  async function equipmentDestination(host2, equipment) {
    if (!equipment) return void 0;
    const name = decodeURIComponent(host2.location.pathname.split("/").pop() ?? "");
    const first = await host2.fetchJson(`/api/hmi/page?name=${encodeURIComponent(name)}`);
    if (first.status !== 200) throw new Error("page lookup unavailable");
    const initial = first.body;
    const names = [
      ...new Set(
        [initial.page?.name, ...(initial.navigation ?? []).map((page) => page.name), ...initial.pages].filter(
          (value) => Boolean(value)
        )
      )
    ];
    for (const pageName of names) {
      const answer = pageName === initial.page?.name ? first : await host2.fetchJson(`/api/hmi/page?name=${encodeURIComponent(pageName)}`);
      if (answer.status !== 200) continue;
      const data = answer.body;
      if (data.bundle !== initial.bundle) throw new Error("the HMI changed during lookup");
      const objects = data.page?.model.object ?? [];
      const object = objects.find((object2) => match(object2, equipment) === 2) ?? objects.find((object2) => match(object2, equipment) === 1);
      if (object) return `/hmi/${encodeURIComponent(pageName)}?focus=${encodeURIComponent(object.id)}`;
    }
    return void 0;
  }
  var EquipmentFocus = class {
    constructor(host2, redraw, id) {
      this.host = host2;
      this.id = id;
      this.scrolled = false;
      this.expires = host2.now() + 5e3;
      if (this.id) host2.later(5e3, redraw);
    }
    apply(surface) {
      if (!this.id) return;
      surface.querySelectorAll("[data-focused]").forEach((node) => node.removeAttribute("data-focused"));
      if (this.host.now() >= this.expires) return;
      const target = Array.from(surface.querySelectorAll("[data-object]")).find(
        (node) => node.getAttribute("data-object") === this.id
      );
      if (!target) return;
      target.setAttribute("data-focused", "true");
      if (!this.scrolled) {
        target.scrollIntoView?.({ block: "nearest", inline: "nearest" });
        this.scrolled = true;
      }
    }
  };
  var EQUIPMENT_FOCUS_CSS = `.hmi-surface [data-focused="true"] { outline: 2px dashed var(--hmi-accent); outline-offset: 6px; }`;

  // src/hmiBuilder/display/commandReason.ts
  var NOT_ACCEPTED = "not accepted";
  function commandReason(outcome, reason) {
    const said = reason.trim();
    if (outcome !== "refused") return said;
    if (said === "" || said.toLowerCase() === NOT_ACCEPTED) return say("Not accepted");
    return say("Not accepted: {reason}", { reason: tabled(said) });
  }

  // src/hmiBuilder/drawing/wrap.ts
  function wrapLines(content, width, size, weight) {
    const lines = [];
    let line = "";
    for (const word of content.split(" ").filter((part) => part.length > 0)) {
      const joined2 = line ? `${line} ${word}` : word;
      if (textWidth(joined2, size, weight) <= width) {
        line = joined2;
        continue;
      }
      if (line) lines.push(line);
      let letters = Array.from(word);
      while (letters.length > 1 && textWidth(letters.join(""), size, weight) > width) {
        let fit = 1;
        while (fit < letters.length - 1 && textWidth(letters.slice(0, fit + 1).join(""), size, weight) <= width) fit += 1;
        lines.push(letters.slice(0, fit).join(""));
        letters = letters.slice(fit);
      }
      line = letters.join("");
    }
    lines.push(line);
    return lines;
  }

  // src/hmiBuilder/drawing/controlLabels.ts
  var TOUCH = 44;
  var CAPTION = { size: 14, weight: 500, line: 18, top: 8 };
  var BUTTON = { size: 16, weight: 650, line: 20, padding: 24, away: 52 };
  var PAGE_BUTTON = { size: 15, weight: 600, line: 20, padding: 24, away: 24 };
  var TALL = 80;
  function isButton(type) {
    return type === "button" || type === "pulse-button" || type === "page-button";
  }
  function buttonLines(object, width, speak = translate) {
    const style = object.type === "page-button" ? PAGE_BUTTON : BUTTON;
    const own = object.text ?? object.label ?? (object.type === "page-button" ? object.click?.page ?? "" : "");
    return wrapLines(speak(own), Math.max(1, width - style.away), style.size, style.weight);
  }
  function labelRoom(object, width, body) {
    switch (object.type) {
      case "setpoint":
      case "numeric-input":
        return body >= TALL ? width - 32 : width - 144;
      case "switch":
        return width - 82;
      case "selector":
        return width / 2 - 20;
      case "slider":
        return width - 8;
      default:
        return void 0;
    }
  }
  function captionLines(object, width, body) {
    if (!object.label || isButton(object.type)) return void 0;
    const room = labelRoom(object, width, body);
    if (room === void 0) return void 0;
    const label = translate(object.label);
    if (textWidth(label, CAPTION.size, CAPTION.weight) <= room) return void 0;
    return wrapLines(label, width - 32, CAPTION.size, CAPTION.weight);
  }
  function captionHeight(lines) {
    return CAPTION.top + lines.length * CAPTION.line;
  }
  function controlSize(object, width) {
    const base2 = Math.max(TOUCH, object.size[1]);
    if (isButton(object.type)) {
      const style = object.type === "page-button" ? PAGE_BUTTON : BUTTON;
      return { height: Math.max(base2, style.padding + style.line * buttonLines(object, width).length) };
    }
    const caption = captionLines(object, width, base2);
    return caption ? { height: base2 + captionHeight(caption), caption } : { height: base2 };
  }

  // src/hmiBuilder/drawing/components/controls.ts
  function roleWord(role) {
    return role === "engineer" ? say("Engineer") : role === "operator" ? say("Operator") : say("Locked");
  }

  // src/hmiBuilder/drawing/components/slider.ts
  var THUMB = 11;
  var NUMBER_ROOM = 64;
  var LABEL_ROOM = 22;
  function sliderLimits(object) {
    return [object.min ?? 0, object.max ?? 100];
  }
  function sliderTrack(object) {
    const [width, height] = object.size;
    const label = object.label ? LABEL_ROOM : 0;
    if (object.variant === "vertical") return [width / 2, height - THUMB - 4, width / 2, label + NUMBER_ROOM / 2 + THUMB];
    const y = object.label ? Math.max(height / 2, label + (height - label) / 2) : height / 2;
    return [THUMB + 4, y, width - NUMBER_ROOM - THUMB, y];
  }
  function sliderValueAt(object, x, y) {
    const [x1, y1, x2, y2] = sliderTrack(object);
    const [min, max] = sliderLimits(object);
    const local = { x: x - object.at[0], y: y - object.at[1] };
    const length = Math.hypot(x2 - x1, y2 - y1);
    const along = length === 0 ? 0 : ((local.x - x1) * (x2 - x1) + (local.y - y1) * (y2 - y1)) / (length * length);
    const share = Math.min(1, Math.max(0, along));
    const factor = 10 ** (object.decimals ?? 0);
    return Math.round((min + share * (max - min)) * factor) / factor;
  }

  // src/hmiBuilder/display/gestures.ts
  function shownValue(object, property, context) {
    const live = context.live(object, property);
    if (!live || live.state === "unknown" || live.staleMs !== void 0) return null;
    return live.value;
  }
  function toggleSwitch(object, context) {
    context.toggle(object, shownValue(object, "value", context));
  }
  function openSelector(object, context) {
    const shown = shownValue(object, "value", context);
    const options = object.options ?? [];
    const current2 = typeof shown === "number" ? options[shown] : shown === null ? void 0 : String(shown);
    const dialog = context.dialog("choices");
    const document2 = dialog.ownerDocument;
    const heading = document2.createElement("h2");
    heading.textContent = object.label !== void 0 ? translate(object.label) : say("Choose");
    const list = document2.createElement("div");
    list.className = "hmi-choices";
    for (const option of options) {
      const choice = document2.createElement("button");
      choice.type = "button";
      choice.textContent = option;
      choice.setAttribute("data-option", option);
      const chosen = option.toLowerCase() === current2?.toLowerCase();
      choice.setAttribute("aria-pressed", String(chosen));
      choice.addEventListener("click", () => {
        context.closeDialog();
        if (!chosen) context.write(object, option, shown);
      });
      list.append(choice);
    }
    const cancel = document2.createElement("button");
    cancel.type = "button";
    cancel.textContent = say("Cancel");
    cancel.setAttribute("data-action", "cancel");
    cancel.addEventListener("click", () => context.closeDialog());
    const actions = document2.createElement("div");
    actions.className = "hmi-actions";
    actions.append(cancel);
    dialog.append(heading, list, actions);
  }
  function chooseMode(object, mode, context) {
    if (mode === void 0) return;
    const shown = shownValue(object, "mode", context);
    if (shown !== null && String(shown).toLowerCase() === mode.toLowerCase()) return;
    context.write(object, mode, shown);
  }
  var SliderDrag = class _SliderDrag {
    constructor(object, context, at, shown) {
      this.object = object;
      this.context = context;
      this.shown = shown;
      this.value = sliderValueAt(object, at.x, at.y);
      context.draft(object, this.value);
    }
    /** A drag that starts at a point of the page. */
    static start(object, at, context) {
      return new _SliderDrag(object, context, at, shownValue(object, "value", context));
    }
    move(at) {
      this.value = sliderValueAt(this.object, at.x, at.y);
      this.context.draft(this.object, this.value);
    }
    end(at) {
      this.move(at);
      this.context.write(this.object, this.value, this.shown);
    }
  };

  // src/hmiBuilder/display/overlay.ts
  var NOTICE_MS = 6e3;
  var OPERATE_CSS = `
.hmi-keypad { display: grid; grid-template-columns: repeat(3, 1fr); gap: 8px; margin: 14px 0 4px; }
.hmi-dialog .hmi-keypad button { height: 56px; padding: 0; border-radius: 12px; border: 1px solid var(--hmi-border); background: var(--hmi-raised); color: var(--hmi-text); font: 600 24px var(--hmi-font); cursor: pointer; }
.hmi-dialog .hmi-keypad button[data-key="back"] { grid-column: span 3; font-size: 22px; }
.hmi-dialog .hmi-keypad ~ .hmi-actions button { min-height: 52px; padding: 12px 28px; font-size: 17px; }
.hmi-session { position: fixed; top: 12px; right: 12px; z-index: 10; display: flex; align-items: center; gap: 10px; padding: 5px 6px 5px 14px; border-radius: 999px; background: var(--hmi-raised); border: 1px solid var(--hmi-border); box-shadow: 0 10px 30px rgba(0, 0, 0, 0.35); font: 500 13px var(--hmi-font); color: var(--hmi-text); }
.hmi-session .hmi-role { padding: 2px 9px; border-radius: 999px; background: color-mix(in srgb, var(--hmi-accent) 18%, transparent); color: var(--hmi-accent); font-size: 12px; font-weight: 600; }
.hmi-session button, .hmi-dialog button { box-sizing: border-box; min-width: 44px; min-height: 44px; font: 600 14px var(--hmi-font); border-radius: 999px; padding: 6px 14px; cursor: pointer; border: 1px solid var(--hmi-border); background: var(--hmi-surface); color: var(--hmi-text); }
.hmi-dialog button[type="submit"], .hmi-dialog [data-action="confirm"] { background: var(--hmi-accent); border-color: var(--hmi-accent); color: var(--hmi-page); }
.hmi-backdrop { position: fixed; inset: 0; z-index: 20; display: grid; place-items: center; background: rgba(0, 0, 0, 0.55); backdrop-filter: blur(3px); }
.hmi-dialog { min-width: 320px; max-width: 440px; display: grid; gap: 14px; padding: 24px; border-radius: 16px; background: var(--hmi-surface); border: 1px solid var(--hmi-border); box-shadow: 0 24px 60px rgba(0, 0, 0, 0.5); font: 14px/1.45 var(--hmi-font); color: var(--hmi-text); }
.hmi-dialog h2 { margin: 0; font: 650 18px var(--hmi-font); }
.hmi-dialog label { display: grid; gap: 6px; color: var(--hmi-muted); font-size: 13px; }
.hmi-dialog input { box-sizing: border-box; min-height: 44px; font: 500 16px var(--hmi-font); padding: 10px 12px; border-radius: 10px; border: 1px solid var(--hmi-border); background: var(--hmi-page); color: var(--hmi-text); }
.hmi-dialog .hmi-actions { display: flex; justify-content: flex-end; gap: 10px; }
.hmi-dialog .hmi-hint { margin: 0; color: var(--hmi-muted); font-size: 13px; }
.hmi-dialog .hmi-error { margin: 0; color: var(--hmi-alarm); font-size: 13px; }
.hmi-notice { position: fixed; left: 50%; bottom: 24px; z-index: 30; transform: translateX(-50%); max-width: min(560px, 90vw); padding: 10px 16px; border-radius: 12px; background: var(--hmi-raised); border: 1px solid var(--hmi-alarm); box-shadow: 0 12px 34px rgba(0, 0, 0, 0.45); font: 500 14px var(--hmi-font); color: var(--hmi-text); }
.hmi-reload, .hmi-link-message { display: flex; align-items: center; gap: 14px; top: 72px; bottom: auto; border-color: var(--hmi-accent); }
.hmi-link-message { width: max-content; }
.hmi-link-message ~ .hmi-reload { top: 136px; }
.hmi-link-message button { box-sizing: border-box; min-width: 44px; min-height: 44px; font: 600 16px var(--hmi-font); border-radius: 999px; padding: 6px 14px; cursor: pointer; border: 1px solid var(--hmi-border); background: var(--hmi-surface); color: var(--hmi-text); }
.hmi-choices { display: grid; gap: 8px; }
.hmi-choices button { text-align: left; font: 600 15px var(--hmi-font); padding: 12px 16px; min-height: 44px; border-radius: 12px; cursor: pointer; border: 1px solid var(--hmi-border); background: var(--hmi-page); color: var(--hmi-text); }
.hmi-choices button[aria-pressed="true"] { border-color: var(--hmi-accent); color: var(--hmi-accent); box-shadow: inset 3px 0 0 var(--hmi-accent); }
.hmi-dialog .hmi-alarm-title { display: flex; align-items: center; gap: 10px; }
.hmi-dialog .hmi-alarm-mark { display: inline-flex; flex: none; }
.hmi-dialog .hmi-facts { display: grid; grid-template-columns: auto 1fr; gap: 6px 18px; margin: 0; }
.hmi-dialog .hmi-facts dt { color: var(--hmi-muted); font-size: 13px; }
.hmi-dialog .hmi-facts dd { margin: 0; font-weight: 600; overflow-wrap: anywhere; }
.hmi-dialog .hmi-alarm-actions, .hmi-dialog .hmi-shelve { justify-content: flex-start; flex-wrap: wrap; }
.hmi-dialog .hmi-alarm-actions button, .hmi-dialog .hmi-shelve button { min-height: 44px; padding: 8px 16px; }
.hmi-dialog [data-action="acknowledge"] { background: var(--hmi-accent); border-color: var(--hmi-accent); color: var(--hmi-page); }
.hmi-reload button { box-sizing: border-box; min-width: 44px; min-height: 44px; font: 600 14px var(--hmi-font); border-radius: 999px; padding: 6px 14px; cursor: pointer; border: 1px solid var(--hmi-accent); background: var(--hmi-accent); color: var(--hmi-page); }
@media ${PHONE_QUERY} {
  .hmi-session { box-sizing: border-box; max-width: calc(100vw - 24px); }
  .hmi-session .hmi-user { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .hmi-dialog { box-sizing: border-box; min-width: 0; width: calc(100vw - 32px); max-width: 440px; max-height: calc(100vh - 32px); max-height: calc(100dvh - 32px); overflow-y: auto; padding: 20px; }
}
`;
  var Overlay = class {
    constructor(container, host2) {
      this.host = host2;
      /** The last press on the page or a popup was a touch: number entries open the on-screen keypad
       * (specification 39, §18 phase 5 item 6). */
      this.touched = false;
      this.noticeTimer = 0;
      this.layer = container.ownerDocument.createElement("div");
      this.layer.className = "hmi-operate";
      container.append(this.layer);
    }
    /** A short notice at the bottom that goes after a few seconds. */
    notice(text2) {
      this.layer.querySelector('[data-part="notice"]')?.remove();
      const note = element(this.layer, "div", text2, "hmi-notice");
      note.setAttribute("data-part", "notice");
      note.setAttribute("role", "status");
      this.layer.append(note);
      const mine = this.noticeTimer += 1;
      this.host.later(NOTICE_MS, () => {
        if (mine === this.noticeTimer) note.remove();
      });
    }
    /** Takes away the notice now: a later command was accepted, so an earlier refusal is past. */
    clearNotice() {
      this.noticeTimer += 1;
      this.layer.querySelector('[data-part="notice"]')?.remove();
    }
    /** A message at the top that stays until it is closed: the link this display was opened with
     * could not be followed, so the start page is shown (specification 39, §11.2 item 3). */
    showLinkMessage(text2) {
      this.layer.querySelector('[data-part="link-message"]')?.remove();
      const note = element(this.layer, "div", "", "hmi-notice hmi-link-message");
      note.setAttribute("data-part", "link-message");
      note.setAttribute("role", "status");
      note.append(element(note, "span", text2));
      const close = button(note, "\u2715", "close");
      close.setAttribute("aria-label", say("Close"));
      close.addEventListener("click", () => note.remove());
      note.append(close);
      this.layer.append(note);
    }
    /** A newer bundle is active: the page tells its user to reload; its commands would be refused
     * as out of date (§16.2.6). */
    showReload() {
      if (this.layer.querySelector('[data-part="reload"]')) return;
      const note = element(this.layer, "div", "", "hmi-notice hmi-reload");
      note.setAttribute("data-part", "reload");
      note.setAttribute("role", "alert");
      note.append(element(note, "span", say("This page has changed. Reload to see the new version.")));
      const again = button(note, say("Reload"), "reload");
      again.addEventListener("click", () => this.host.reload());
      note.append(again);
      this.layer.append(note);
    }
    /** A new dialog in place of any open one. */
    dialog(tag, part) {
      this.closeDialog();
      const document2 = this.layer.ownerDocument;
      const backdrop = document2.createElement("div");
      backdrop.className = "hmi-backdrop";
      backdrop.setAttribute("data-part", "backdrop");
      const dialog = document2.createElement(tag);
      dialog.className = "hmi-dialog";
      dialog.setAttribute("data-part", part);
      dialog.setAttribute("role", "dialog");
      backdrop.append(dialog);
      this.layer.append(backdrop);
      return dialog;
    }
    closeDialog() {
      this.layer.querySelector('[data-part="backdrop"]')?.remove();
    }
  };
  function element(parent, tag, text2, className) {
    const created = parent.ownerDocument.createElement(tag);
    if (text2) created.textContent = text2;
    if (className) created.className = className;
    return created;
  }
  function button(parent, text2, action) {
    const created = parent.ownerDocument.createElement("button");
    created.type = "button";
    created.textContent = text2;
    if (action) created.setAttribute("data-action", action);
    return created;
  }
  function labelledInput(form, text2, name, autocomplete) {
    const label = element(form, "label", text2);
    const input = form.ownerDocument.createElement("input");
    input.name = name;
    input.setAttribute("autocomplete", autocomplete);
    label.append(input);
    form.append(label);
    return input;
  }

  // src/hmiBuilder/display/sentCommands.ts
  var REMEMBERED_COMMANDS = 1024;
  var SentCommands = class {
    constructor() {
      this.sent = /* @__PURE__ */ new Map();
    }
    /** Remembers that `from` sent the command `id`. */
    add(id, from) {
      this.sent.set(id, from);
      if (this.sent.size > REMEMBERED_COMMANDS) {
        const oldest = this.sent.keys().next();
        if (!oldest.done) this.sent.delete(oldest.value);
      }
    }
    /** What sent the command `id`, while it is remembered. */
    from(id) {
      return this.sent.get(id);
    }
  };

  // src/hmiBuilder/display/commands.ts
  var BUTTONS = ["button", "pulse-button"];
  var ENTRIES = ["setpoint", "numeric-input"];
  var CHOOSERS = ["switch", "selector", "mode-selector"];
  var OUTCOME_FADE_MS = 4e3;
  var CommandSurface = class {
    constructor(host2, surface, bundle, session, overlay, redraw, liveAt) {
      this.host = host2;
      this.surface = surface;
      this.bundle = bundle;
      this.session = session;
      this.overlay = overlay;
      this.redraw = redraw;
      this.liveAt = liveAt;
      /** The latest outcome on each control, by object id. */
      this.outcomes = /* @__PURE__ */ new Map();
      /** The control each of the newest commands came from, by command id. */
      this.sentFrom = new SentCommands();
      /** Values being entered on controls, by object id, until they are sent (§5.8). */
      this.entered = /* @__PURE__ */ new Map();
      /** What the gestures of §5.8 use. */
      this.gestures = {
        live: (object, property) => {
          const binding = object.bind[property];
          const value = this.liveAt(binding?.path ?? "");
          return binding?.quality ? withQuality(value, this.liveAt(binding.quality)) : value;
        },
        write: (object, value, shown) => this.asked(
          object,
          () => void this.send(object, "write", value, shown),
          () => this.dropDraft(object.id)
        ),
        toggle: (object, shown) => this.asked(object, () => void this.send(object, "toggle", void 0, shown)),
        dialog: (part) => this.overlay.dialog("div", part),
        closeDialog: () => this.overlay.closeDialog(),
        draft: (object, value) => {
          if (value === void 0) this.entered.delete(object.id);
          else this.entered.set(object.id, value);
          this.redraw();
        }
      };
    }
    /** The latest outcome on each control. */
    states() {
      return Object.fromEntries(this.outcomes);
    }
    /** The values being entered on controls. */
    drafts() {
      return Object.fromEntries(this.entered);
    }
    /** The controls the session may not use: the role that may, or "none" (§5.9 item 5). The page
     * data names the role each control needs and the session the roles it may act as (§12.4 item 4),
     * both from the runtime. Without a session every control is read-only instead. */
    locked() {
      if (this.session.readOnly) return {};
      const actsAs = this.session.actsAs;
      const locked = {};
      for (const [id, needed] of Object.entries(this.surface.roles ?? {})) {
        if (needed === null) locked[id] = "none";
        else if (!actsAs.includes(needed)) locked[id] = needed;
      }
      return locked;
    }
    /** A later outcome from the stream; whether it was one of this surface's commands. */
    receive(command) {
      const from = this.sentFrom.from(command.id);
      if (!from) return false;
      this.setOutcome(from, { outcome: command.outcome, reason: command.reason });
      return true;
    }
    /** A click on a drawn object; `option` is the mode or option clicked inside it. */
    click(objectId, option) {
      const object = this.usable(objectId, [...BUTTONS, ...ENTRIES, ...CHOOSERS]);
      if (!object) return;
      if (BUTTONS.includes(object.type)) {
        const action = object.type === "pulse-button" ? "pulse" : object.action ?? "set";
        this.asked(object, () => void this.send(object, action));
      } else if (object.type === "switch") {
        toggleSwitch(object, this.gestures);
      } else if (object.type === "selector") {
        openSelector(object, this.gestures);
      } else if (object.type === "mode-selector") {
        chooseMode(object, option, this.gestures);
      } else {
        this.showEntry(object);
      }
    }
    /** A press on a drawn object at a point of the page; whether it started dragging a slider. */
    press(objectId, at) {
      const object = this.usable(objectId, ["slider"]);
      this.dragging = object ? SliderDrag.start(object, at, this.gestures) : void 0;
      return this.dragging !== void 0;
    }
    /** The pointer moved while a slider is dragged. */
    drag(at) {
      this.dragging?.move(at);
    }
    /** The pointer was released: a dragged slider writes its value. */
    release(at) {
      const dragging = this.dragging;
      this.dragging = void 0;
      dragging?.end(at);
    }
    /** The control with this id when it is one of `types` and may be used; without a session it
     * asks to log in instead. */
    usable(objectId, types) {
      const object = this.surface.model.object.find((candidate) => candidate.id === objectId);
      if (!object || !types.includes(object.type)) return void 0;
      if (this.session.readOnly) {
        this.session.showLogin(say("Log in to operate."));
        return void 0;
      }
      const locked = this.locked()[objectId];
      if (locked) {
        this.overlay.notice(
          locked === "none" ? say("Locked") : say("This needs the {role} role.", { role: roleWord(locked) })
        );
        return void 0;
      }
      return object;
    }
    /** A control's latest outcome; an applied or confirmed one fades after a few seconds. A refusal
     * reads "Not accepted: <reason>" beside the control (§21.2 item 3). */
    setOutcome(objectId, state5) {
      if (state5.reason) state5 = { ...state5, reason: commandReason(state5.outcome, state5.reason) };
      this.outcomes.set(objectId, state5);
      if (state5.outcome !== "applied" && state5.outcome !== "confirmed") return;
      this.host.later(OUTCOME_FADE_MS, () => {
        if (this.outcomes.get(objectId) !== state5) return;
        this.outcomes.delete(objectId);
        this.redraw();
      });
    }
    /** Drops the refusal marks of the controls other than `except`: a refusal answered an earlier
     * click, and once a later command is accepted it no longer describes the equipment. Unknown and
     * timed-out outcomes stay, as those commands may still have acted. */
    dropRefusals(except) {
      for (const [id, state5] of this.outcomes) {
        if (id !== except && state5.outcome === "refused") this.outcomes.delete(id);
      }
    }
    dropDraft(objectId) {
      if (this.entered.delete(objectId)) this.redraw();
    }
    /** Runs `then` straight away, or after the control's question is answered yes; `cancelled`
     * when it is answered no. */
    asked(object, then, cancelled = () => void 0) {
      if (!object.confirm) {
        then();
        return;
      }
      const dialog = this.overlay.dialog("div", "confirm");
      dialog.append(element(dialog, "h2", object.confirm));
      const actions = element(dialog, "div", "", "hmi-actions");
      const cancel = button(dialog, say("Cancel"), "cancel");
      const yes = button(dialog, say("Send"), "confirm");
      cancel.addEventListener("click", () => {
        this.overlay.closeDialog();
        cancelled();
      });
      yes.addEventListener("click", () => {
        this.overlay.closeDialog();
        then();
      });
      actions.append(cancel, yes);
      dialog.append(actions);
    }
    async send(object, action, value, shown) {
      const id = commandId();
      this.sentFrom.add(id, object.id);
      this.setOutcome(object.id, { outcome: "pending" });
      this.redraw();
      const body = {
        id,
        bundle: this.bundle,
        page: this.surface.name,
        object: object.id,
        action: object.command ? "invoke" : action
      };
      if (value !== void 0) body.value = value;
      if (shown !== void 0) body.shown = shown;
      let answer;
      try {
        answer = await this.host.postJson("/api/hmi/command", body);
      } catch {
        this.setOutcome(object.id, {
          outcome: "unknown",
          reason: say("The connection was lost before the outcome was known.")
        });
        this.overlay.notice(say("The connection was lost before the outcome was known."));
        this.entered.delete(object.id);
        this.redraw();
        return;
      }
      this.entered.delete(object.id);
      const reply = answer.body;
      if (answer.status === 200 && reply?.outcome) {
        this.setOutcome(object.id, { outcome: reply.outcome, reason: reply.reason });
        if (reply.outcome === "applied" || reply.outcome === "confirmed" || reply.outcome === "pending") {
          this.overlay.clearNotice();
          this.dropRefusals(object.id);
        }
        if (reply.outcome === "refused" && reply.login)
          this.session.showLogin(
            say("Log in to {runtime} with a named account on that runtime. The command has not been sent.", {
              runtime: reply.login
            }),
            reply.login
          );
        else if ((reply.outcome === "refused" || reply.outcome === "failed") && reply.reason)
          this.overlay.notice(commandReason(reply.outcome, reply.reason));
      } else {
        const reason = reply?.error ?? say("The runtime answered {status}.", { status: answer.status });
        this.setOutcome(object.id, { outcome: "refused", reason });
        this.overlay.notice(reason);
      }
      this.redraw();
    }
    /** Asks for a number, shows the control's limits, and sends what is typed. */
    showEntry(object) {
      const path = object.bind.value?.path ?? "";
      const live = this.liveAt(path);
      const unit = withValueFormat(object, { formats: this.surface.formats, values: live ? { [path]: live } : {} }).unit;
      const form = this.overlay.dialog("form", "entry");
      form.append(element(form, "h2", object.label !== void 0 ? translate(object.label) : say("New value")));
      const field2 = element(form, "label", `${say("Value")}${unit ? ` (${unit})` : ""}`);
      const input = form.ownerDocument.createElement("input");
      input.name = "value";
      input.inputMode = "decimal";
      input.setAttribute("autocomplete", "off");
      const current2 = live?.value;
      input.value = typeof current2 === "number" ? String(current2) : "";
      field2.append(input);
      form.append(field2);
      const limit = (value) => value === void 0 ? say("any") : formatValue(value, {});
      const limits = object.min !== void 0 || object.max !== void 0 ? `${say("Between {min} and {max}", { min: limit(object.min), max: limit(object.max) })}${unit ? ` ${unit}` : ""}` : "";
      if (limits) form.append(element(form, "p", limits, "hmi-hint"));
      if (this.overlay.touched) {
        input.inputMode = "none";
        const keypad = element(form, "div", "", "hmi-keypad");
        keypad.setAttribute("data-part", "keypad");
        const keys = [
          ["7", "7"],
          ["8", "8"],
          ["9", "9"],
          ["4", "4"],
          ["5", "5"],
          ["6", "6"],
          ["1", "1"],
          ["2", "2"],
          ["3", "3"],
          ["sign", "\xB1"],
          ["0", "0"],
          [".", "."],
          ["back", "\u232B"]
        ];
        for (const [key, label] of keys) {
          const pressed = button(form, label);
          pressed.setAttribute("data-key", key);
          pressed.addEventListener("click", () => {
            if (key === "back") input.value = input.value.slice(0, -1);
            else if (key === "sign") input.value = input.value.startsWith("-") ? input.value.slice(1) : `-${input.value}`;
            else if (key !== "." || !input.value.includes(".")) input.value += key;
          });
          keypad.append(pressed);
        }
        form.append(keypad);
      }
      const actions = element(form, "div", "", "hmi-actions");
      const cancel = button(form, say("Cancel"), "cancel");
      cancel.type = "button";
      cancel.addEventListener("click", () => this.overlay.closeDialog());
      const submit = button(form, say("Send"));
      submit.type = "submit";
      actions.append(cancel, submit);
      form.append(actions);
      form.addEventListener("submit", (event) => {
        event.preventDefault();
        const entry = input.value.trim();
        this.overlay.closeDialog();
        this.asked(object, () => void this.send(object, "write", entry));
      });
      input.focus();
    }
  };
  function commandId() {
    const random = new Uint32Array(3);
    const crypto = globalThis.crypto;
    if (crypto?.getRandomValues) crypto.getRandomValues(random);
    else for (let index = 0; index < random.length; index += 1) random[index] = Math.floor(Math.random() * 2 ** 32);
    return `c-${Date.now().toString(36)}-${Array.from(random, (part) => part.toString(36)).join("")}`;
  }

  // src/hmiBuilder/display/alarmActions.ts
  function durationName(seconds) {
    return seconds < 3600 ? say("{minutes} min", { minutes: seconds / 60 }) : say("{hours} h", { hours: seconds / 3600 });
  }
  var ACTIONS = {
    acknowledge: "Acknowledge",
    shelve: "Shelve",
    unshelve: "Unshelve",
    reset: "Reset",
    comment: "Comment",
    "remove-from-service": "Take out of service",
    "return-to-service": "Return to service"
  };
  var OUTCOMES = {
    refused: "Not accepted",
    "timed-out": "Timed out",
    unknown: "Unknown"
  };
  function outcomeSaid(outcome, reason) {
    if (reason) return commandReason(outcome, reason);
    const named = OUTCOMES[outcome];
    return named ? say(named) : outcome;
  }
  var TABS = ["active", "shelved", "suppressed", "out_of_service"];
  var AlarmActions = class {
    constructor(host2, session, overlay, redraw, mark = () => "") {
      this.host = host2;
      this.session = session;
      this.overlay = overlay;
      this.redraw = redraw;
      this.mark = mark;
      /** What each of the newest actions was, by command id, for its later outcome. */
      this.sent = new SentCommands();
      /** The actions on their way, by command id: from the press until the runtime's answer, and an
       * applied action until the next alarm list or its final outcome (§13.5 item 4). */
      this.pending = /* @__PURE__ */ new Map();
    }
    /** The actions on their way, by alarm path, for the drawing. */
    pendingActions() {
      const pending = {};
      for (const { alarm, action } of this.pending.values()) (pending[alarm] ?? (pending[alarm] = [])).push(action);
      return pending;
    }
    /** The runtime's alarm list arrived: it shows what each applied action did, so those actions
     * are no longer pending. */
    listed() {
      for (const [id, pending] of this.pending) if (pending.applied) this.pending.delete(id);
    }
    /** Moves the action `id` on by its outcome: pending stays, applied waits for the next alarm
     * list, and any other outcome, or none, is final. */
    settle(id, outcome) {
      const pending = this.pending.get(id);
      if (!pending || outcome === "pending") return;
      if (outcome === "applied") pending.applied = true;
      else this.pending.delete(id);
    }
    /**
     * A click in a drawn surface: a tab, a page, an action button or a row of the alarm list with
     * `objectId`. Whether it was one; `redraw` shows a changed tab or page.
     */
    click(clicked, objectId, view, redraw) {
      if (!clicked || !objectId) return false;
      const equipment = clicked.closest('[data-part="equipment-alarm"]')?.getAttribute("data-alarm");
      if (equipment) {
        const row = view.summary?.active.find((candidate) => candidate.path === equipment);
        if (row) this.open(row, "active", view.summary);
        return true;
      }
      const tab = clicked.closest("[data-alarm-tab]")?.getAttribute("data-alarm-tab");
      if (tab && TABS.includes(tab)) {
        view.views[objectId] = { ...view.views[objectId], tab, first: 0 };
        redraw();
        return true;
      }
      const chip2 = clicked.closest("[data-alarm-filter]");
      if (chip2) {
        const current2 = view.views[objectId] ?? {};
        const filter = { ...current2.filter };
        const kind = chip2.getAttribute("data-alarm-filter");
        if (kind === "priority") {
          const value = chip2.getAttribute("data-value") ?? "";
          const chosen = filter.priorities ?? [];
          filter.priorities = chosen.includes(value) ? chosen.filter((priority) => priority !== value) : [...chosen, value];
        } else if (kind === "unacknowledged") {
          filter.unacknowledged = !filter.unacknowledged;
        } else if (kind === "text") {
          this.search(objectId, view, redraw);
          return true;
        } else if (kind === "equipment") {
          this.chooseEquipment(objectId, view, redraw);
          return true;
        }
        view.views[objectId] = { ...current2, first: 0, filter: kind === "clear" ? void 0 : filter };
        redraw();
        return true;
      }
      const column = clicked.closest("[data-alarm-sort]")?.getAttribute("data-alarm-sort");
      if (column) {
        const current2 = view.views[objectId]?.sort;
        const reversed = current2?.column === column ? !current2.reversed : false;
        view.views[objectId] = { ...view.views[objectId], first: 0, sort: { column, reversed } };
        redraw();
        return true;
      }
      const page = clicked.closest("[data-page-first]")?.getAttribute("data-page-first");
      if (page !== null && page !== void 0) {
        view.views[objectId] = { ...view.views[objectId], first: Number(page) };
        redraw();
        return true;
      }
      if (clicked.closest("[data-disabled]")) return true;
      const action = clicked.closest("[data-alarm-action]");
      if (action) {
        const alarm = action.getAttribute("data-alarm") ?? "";
        const row = rowOf(view, objectId, alarm);
        void this.act(alarm, action.getAttribute("data-alarm-action") ?? "", void 0, row?.message);
        return true;
      }
      const picked = clicked.closest('[data-part="alarm-row"]')?.getAttribute("data-alarm");
      if (picked) {
        const row = rowOf(view, objectId, picked);
        if (row) this.open(row, view.views[objectId]?.tab ?? "active", view.summary);
        return true;
      }
      return false;
    }
    /** The search: the list keeps the rows holding the text while it is typed. */
    search(objectId, view, redraw) {
      const dialog = this.overlay.dialog("div", "alarm-search");
      dialog.append(element(dialog, "h2", say("Search")));
      const input = dialog.ownerDocument.createElement("input");
      input.type = "search";
      input.name = "search";
      input.value = view.views[objectId]?.filter?.text ?? "";
      input.addEventListener("input", () => {
        const current2 = view.views[objectId] ?? {};
        view.views[objectId] = { ...current2, first: 0, filter: { ...current2.filter, text: input.value } };
        redraw();
      });
      const close = button(dialog, say("Close"), "close");
      close.addEventListener("click", () => this.overlay.closeDialog());
      const actions = element(dialog, "div", "", "hmi-actions");
      actions.append(close);
      dialog.append(input, actions);
      input.focus();
    }
    /** The equipment of the open tab's alarms to choose from, by tag. */
    chooseEquipment(objectId, view, redraw) {
      const current2 = view.views[objectId] ?? {};
      const rows = view.summary?.[current2.tab ?? "active"] ?? [];
      const equipment = [
        ...new Set(rows.map((row) => row.equipment).filter((path) => Boolean(path)))
      ].sort();
      const dialog = this.overlay.dialog("div", "alarm-equipment");
      dialog.append(element(dialog, "h2", say("Equipment")));
      const choices = element(dialog, "div", "", "hmi-actions");
      for (const path of equipment) {
        const choice = button(dialog, path.split(".").pop() ?? path);
        choice.setAttribute("data-equipment", path);
        if (current2.filter?.equipment === path) choice.setAttribute("aria-pressed", "true");
        choice.addEventListener("click", () => {
          this.overlay.closeDialog();
          view.views[objectId] = { ...current2, first: 0, filter: { ...current2.filter, equipment: path } };
          redraw();
        });
        choices.append(choice);
      }
      const close = button(dialog, say("Close"), "close");
      close.addEventListener("click", () => this.overlay.closeDialog());
      choices.append(close);
      dialog.append(choices);
    }
    /** A later outcome from the stream; whether it was one of the actions sent here. */
    receive(command) {
      const what = this.sent.from(command.id);
      if (what === void 0) return false;
      this.settle(command.id, command.outcome);
      if (command.outcome === "timed-out" || command.outcome === "unknown" || command.outcome === "refused") {
        this.overlay.notice(`${what}: ${outcomeSaid(command.outcome, command.reason)}`);
      }
      return true;
    }
    /** Sends an action for an alarm; without a session it asks to log in instead (§12.4). The same
     * action for the same alarm while one is on its way sends nothing (§13.5 item 4). */
    async act(alarm, action, value, message) {
      if ([...this.pending.values()].some((pending) => pending.alarm === alarm && pending.action === action)) return;
      if (this.session.readOnly) {
        this.session.showLogin(say("Log in to operate."));
        return;
      }
      const id = commandId();
      const named = ACTIONS[action];
      const what = `${named ? say(named) : action} ${translate(message || alarm)}`;
      this.sent.add(id, what);
      this.pending.set(id, { alarm, action, applied: false });
      this.redraw();
      const body = { id, alarm, action };
      if (value !== void 0) body.value = value;
      let answer;
      try {
        answer = await this.host.postJson("/api/hmi/alarm", body);
      } catch {
        this.settle(id, "unknown");
        this.redraw();
        this.overlay.notice(`${what}: ${say("The connection was lost before the outcome was known.")}`);
        return;
      }
      const reply = answer.body;
      this.settle(id, answer.status === 200 ? reply?.outcome : void 0);
      this.redraw();
      if (answer.status !== 200 || !reply?.outcome) {
        this.overlay.notice(
          `${what}: ${reply?.error ?? say("The runtime answered {status}.", { status: answer.status })}`
        );
      } else if (reply.outcome === "refused" || reply.outcome === "timed-out") {
        this.overlay.notice(`${what}: ${outcomeSaid(reply.outcome, reply.reason)}`);
      }
    }
    /** The alarm with its facts and the actions its state allows, as the runtime sends them (§5.7, item 4). */
    open(row, tab, summary) {
      const dialog = this.overlay.dialog("div", "alarm");
      dialog.setAttribute("aria-label", row.message || row.path);
      const title = element(dialog, "h2", "", "hmi-alarm-title");
      const mark = element(title, "span", "", "hmi-alarm-mark");
      mark.innerHTML = this.mark(row.priority);
      title.append(mark, element(title, "span", row.message || row.path));
      dialog.append(title);
      const facts = element(dialog, "dl", "", "hmi-facts");
      const fact = (name, content) => {
        facts.append(element(facts, "dt", name), element(facts, "dd", content));
      };
      fact(say("Alarm"), row.path);
      fact(say("Priority"), priorityName(alarmPriority(row.priority)));
      fact(say("State"), rowStateName(row, tab));
      fact(say("Since"), timeOfDay(row.since_ms));
      fact(say("First out"), row.first_out ? say("Yes") : say("No"));
      fact(say("Raised"), String(row.raise_count));
      dialog.append(facts);
      const equipment = button(dialog, say("Show equipment"), "show-equipment");
      equipment.disabled = true;
      const equipmentReason = element(dialog, "p", say("Finding equipment\u2026"), "hmi-hint");
      void equipmentDestination(this.host, row.equipment ?? "").then((url) => {
        if (!dialog.isConnected) return;
        equipment.disabled = !url;
        equipmentReason.textContent = url ? "" : say("Equipment is not shown on a page.");
        equipmentReason.hidden = Boolean(url);
        if (url) equipment.addEventListener("click", () => this.host.navigate(url));
      }).catch(() => {
        if (dialog.isConnected) equipmentReason.textContent = say("Unable to find equipment.");
      });
      const actions = element(dialog, "div", "", "hmi-actions hmi-alarm-actions");
      actions.append(equipment);
      const offer = (action, value, label = ACTIONS[action] ? say(ACTIONS[action]) : action) => {
        const offered = button(dialog, label, action);
        offered.addEventListener("click", () => {
          this.overlay.closeDialog();
          void this.act(row.path, action, value, row.message);
        });
        return offered;
      };
      const allowed = row.actions ?? [];
      for (const action of allowed) {
        if (action !== "shelve" && action !== "comment") actions.append(offer(action));
      }
      if (actions.childElementCount > 0) dialog.append(actions);
      dialog.append(equipmentReason);
      if (allowed.includes("shelve")) {
        dialog.append(element(dialog, "p", say("Shelve for"), "hmi-hint"));
        const shelve = element(dialog, "div", "", "hmi-actions hmi-shelve");
        for (const seconds of summary?.shelve_for ?? []) {
          const offered = offer("shelve", seconds, durationName(seconds));
          offered.setAttribute("data-shelve", String(seconds));
          shelve.append(offered);
        }
        dialog.append(shelve);
      }
      const footer = element(dialog, "div", "", "hmi-actions");
      const close = button(dialog, say("Close"), "cancel");
      close.addEventListener("click", () => this.overlay.closeDialog());
      footer.append(close);
      if (allowed.includes("comment")) {
        const comment = element(dialog, "label", say("Comment"));
        const input = dialog.ownerDocument.createElement("input");
        input.name = "comment";
        if (summary?.comment_max_chars) input.maxLength = summary.comment_max_chars;
        input.setAttribute("autocomplete", "off");
        comment.append(input);
        dialog.append(comment);
        const add2 = button(dialog, say("Add comment"), "comment");
        add2.addEventListener("click", () => {
          this.overlay.closeDialog();
          void this.act(row.path, "comment", input.value.trim(), row.message);
        });
        footer.append(add2);
      }
      dialog.append(footer);
    }
  };
  function rowOf(view, objectId, path) {
    const tab = view.views[objectId]?.tab ?? "active";
    return view.summary?.[tab].find((row) => row.path === path);
  }

  // src/hmiBuilder/display/session.ts
  var SessionControl = class {
    constructor(host2, overlay, changed, slot) {
      this.host = host2;
      this.overlay = overlay;
      this.changed = changed;
      this.slot = slot;
    }
    /** Reads the session the page opened with. */
    async start() {
      try {
        const answer = await this.host.fetchJson("/api/hmi/session");
        this.session = answer.status === 200 ? sessionOf(answer.body) : void 0;
      } catch {
        this.session = void 0;
      }
      this.showBar();
    }
    /** Without a session the controls cannot be used (§12.4). */
    get readOnly() {
      return this.session === void 0;
    }
    /** The session's role, if there is a session. */
    get role() {
      return this.session?.role;
    }
    /** The roles the session may act as, as the runtime says; none without a session. */
    get actsAs() {
      return this.session?.acts_as ?? [];
    }
    /** Whether the session may change settings, as the runtime says (§21.4 item 1). */
    get mayChangeSettings() {
      return this.session?.may_change_settings === true;
    }
    /** The session the stream reports; only a session that ends asks to log in again. */
    receive(session) {
      const had = this.session !== void 0;
      this.session = sessionOf(session);
      this.showBar();
      if (had && !this.session) this.showLogin(say("Your session ended. Log in to operate."));
    }
    showLogin(message, peer) {
      const form = this.overlay.dialog("form", "login");
      form.append(element(form, "h2", peer ? `${say("Log in")} \xB7 ${peer}` : say("Log in")));
      form.append(element(form, "p", message, "hmi-hint"));
      const user = labelledInput(form, say("User"), "user", "username");
      const password = labelledInput(form, say("Password"), "password", "current-password");
      password.type = "password";
      const error = element(form, "p", "", "hmi-error");
      form.append(error);
      const actions = element(form, "div", "", "hmi-actions");
      const cancel = button(form, say("Not now"), "cancel");
      cancel.type = "button";
      cancel.addEventListener("click", () => this.overlay.closeDialog());
      const submit = button(form, say("Log in"));
      submit.type = "submit";
      actions.append(cancel, submit);
      form.append(actions);
      form.addEventListener("submit", (event) => {
        event.preventDefault();
        void this.login(user.value, password.value, error, peer);
      });
      user.focus();
    }
    async login(user, password, error, peer) {
      try {
        const answer = await this.host.postJson("/api/hmi/login", { user, password, ...peer ? { peer } : {} });
        const session = answer.status === 200 ? sessionOf(answer.body) : void 0;
        if (!session) {
          error.textContent = answer.body?.error ?? say("The login was refused.");
          return;
        }
        if (!peer) this.session = session;
        this.overlay.closeDialog();
        this.showBar();
        this.changed();
      } catch {
        error.textContent = say("The runtime cannot be reached.");
      }
    }
    async logout() {
      try {
        await this.host.postJson("/api/hmi/logout", {});
      } catch {
      }
      this.session = void 0;
      this.showBar();
      this.changed();
    }
    /** The session bar: the user and role with Log out, or Log in (§12.4). */
    showBar() {
      const home = this.slot ?? this.overlay.layer;
      home.querySelector('[data-part="session"]')?.remove();
      const bar = element(home, "div", "", this.slot ? "hmi-session hmi-session-inline" : "hmi-session");
      bar.setAttribute("data-part", "session");
      if (this.session) {
        bar.append(
          element(bar, "span", this.session.user, "hmi-user"),
          element(bar, "span", roleName(this.session.role), "hmi-role")
        );
        const out = button(bar, say("Log out"), "logout");
        out.addEventListener("click", () => void this.logout());
        bar.append(out);
      } else {
        const login = button(bar, say("Log in"), "login");
        login.addEventListener("click", () => this.showLogin(say("Log in to operate.")));
        bar.append(login);
      }
      if (this.slot) home.append(bar);
      else home.prepend(bar);
    }
  };
  function sessionOf(body) {
    const session = body;
    if (typeof session?.user !== "string" || typeof session.role !== "string") return void 0;
    const actsAs = Array.isArray(session.acts_as) ? session.acts_as.filter((role) => typeof role === "string") : [];
    return {
      user: session.user,
      role: session.role,
      acts_as: actsAs,
      may_change_settings: session.may_change_settings === true
    };
  }
  function roleName(role) {
    return role.charAt(0).toUpperCase() + role.slice(1);
  }

  // src/hmiBuilder/display/settingValues.ts
  function settingLabel(setting) {
    return setting.unit ? `${setting.title} (${setting.unit})` : setting.title;
  }
  function settingText(value) {
    return value === null ? "" : String(value);
  }

  // src/hmiBuilder/display/settings.ts
  var SETTINGS_CSS = `
.hmi-dialog.hmi-settings-form { width: min(560px, 92vw); max-width: none; max-height: min(86vh, 760px); display: flex; flex-direction: column; gap: 0; padding: 0; overflow: hidden; }
.hmi-settings-form > h2 { padding: 20px 24px 12px; }
.hmi-settings-fields { flex: 1 1 auto; min-height: 0; overflow: auto; display: grid; align-content: start; gap: 16px; padding: 4px 24px 18px; }
.hmi-settings-field { display: grid; gap: 6px; }
.hmi-settings-field span { font-weight: 600; font-size: 14px; color: var(--hmi-text); }
.hmi-settings-field small { color: var(--hmi-muted); font-size: 13px; line-height: 1.4; }
.hmi-settings-field input, .hmi-settings-field select { box-sizing: border-box; min-height: 44px; width: 100%; color: var(--hmi-text); background: var(--hmi-page); border: 1px solid var(--hmi-border); border-radius: 10px; padding: 8px 12px; font: 500 16px var(--hmi-font); }
.hmi-settings-field input[type=checkbox] { width: 22px; min-height: 22px; justify-self: start; }
.hmi-settings-field [aria-invalid=true] { border-color: var(--hmi-alarm); }
.hmi-settings-footer { position: sticky; bottom: 0; display: flex; align-items: center; gap: 10px; padding: 14px 24px; border-top: 1px solid var(--hmi-border); background: var(--hmi-surface); }
.hmi-settings-result { flex: 1; min-width: 0; margin: 0; color: var(--hmi-muted); font-size: 13px; }
.hmi-settings-result[data-refused] { color: var(--hmi-alarm); }
`;
  function field(form, setting) {
    const document2 = form.ownerDocument;
    if (setting.choices?.length) {
      const select = document2.createElement("select");
      select.name = setting.member;
      const options = [...setting.choices];
      if (setting.value !== null && !options.some((choice) => String(choice.value) === settingText(setting.value))) {
        options.push({ value: setting.value, title: settingText(setting.value) });
      }
      for (const choice of options) {
        const option = document2.createElement("option");
        option.value = String(choice.value);
        option.textContent = choice.title;
        select.append(option);
      }
      select.value = settingText(setting.value);
      return select;
    }
    const input = document2.createElement("input");
    input.name = setting.member;
    if (setting.kind === "bool") {
      input.type = "checkbox";
      input.checked = setting.value === true;
      return input;
    }
    input.type = "text";
    input.value = settingText(setting.value);
    input.setAttribute("autocomplete", "off");
    if (setting.kind === "integer") input.inputMode = "numeric";
    else if (setting.kind === "real" || setting.kind === "time") input.inputMode = "decimal";
    return input;
  }
  function read(input) {
    return input.tagName === "INPUT" && input.type === "checkbox" ? input.checked : input.value;
  }
  function write(input, entered) {
    if (typeof entered === "boolean") input.checked = entered;
    else input.value = entered;
  }
  var EquipmentSettings = class {
    constructor(host2, overlay, session) {
      this.host = host2;
      this.overlay = overlay;
      this.session = session;
    }
    /** Opens the Settings dialog of a panel popup, `faceplate:<page>/<object id>`, titled by its
     * equipment ("P101 — Pump"). */
    async open(faceplate, title) {
      if (this.session.readOnly) {
        this.session.showLogin(say("Log in to change settings."));
        return;
      }
      if (!this.session.mayChangeSettings) {
        this.overlay.notice(say("This needs the {role} role.", { role: say("Engineer") }));
        return;
      }
      const form = this.overlay.dialog("form", "equipment-settings");
      form.classList.add("hmi-settings-form");
      form.append(element(form, "h2", `${title} \xB7 ${say("Settings")}`));
      const fields = element(form, "div", "", "hmi-settings-fields");
      fields.setAttribute("data-part", "settings-fields");
      fields.append(element(fields, "p", say("Loading settings\u2026"), "hmi-hint"));
      const footer = element(form, "div", "", "hmi-settings-footer");
      footer.setAttribute("data-part", "settings-footer");
      const result = element(footer, "p", "", "hmi-settings-result");
      result.setAttribute("data-part", "settings-result");
      result.setAttribute("role", "status");
      const cancel = button(footer, say("Cancel"), "cancel");
      cancel.addEventListener("click", () => this.overlay.closeDialog());
      const drafting = () => {
        cancel.textContent = say("Cancel");
      };
      form.addEventListener("input", drafting);
      form.addEventListener("change", drafting);
      const apply = button(footer, say("Apply"), "apply");
      apply.type = "submit";
      apply.disabled = true;
      const keep = this.host.keepSettings ? button(footer, say("Keep in project"), "keep") : void 0;
      if (keep) keep.disabled = true;
      footer.append(result, cancel, ...keep ? [keep] : [], apply);
      form.append(fields, footer);
      let shown = [];
      let instance;
      const inputs = /* @__PURE__ */ new Map();
      const showing = /* @__PURE__ */ new Map();
      let busy = false;
      const report = (text2, refused = false) => {
        result.textContent = text2;
        if (refused) result.setAttribute("data-refused", "true");
        else result.removeAttribute("data-refused");
      };
      const send = async (body) => {
        const answer = await this.host.postJson("/api/hmi/settings", { faceplate, ...body });
        const reply = answer.body;
        if (!reply || typeof reply !== "object") throw new Error("no answer");
        return reply;
      };
      const render = (settings, draft) => {
        shown = settings;
        inputs.clear();
        showing.clear();
        fields.replaceChildren();
        for (const setting of settings) {
          const label = element(fields, "label", "", "hmi-settings-field");
          label.setAttribute("data-member", setting.member);
          label.append(element(label, "span", settingLabel(setting)));
          const input = field(form, setting);
          showing.set(setting.member, read(input));
          const kept = draft.get(setting.member);
          if (kept !== void 0) write(input, kept);
          label.append(input);
          if (setting.help) label.append(element(label, "small", setting.help));
          fields.append(label);
          inputs.set(setting.member, input);
        }
        apply.disabled = settings.length === 0;
        if (keep) keep.disabled = settings.length === 0;
      };
      const drafted = () => {
        const draft = /* @__PURE__ */ new Map();
        for (const setting of shown) {
          const input = inputs.get(setting.member);
          if (!input) continue;
          const entered = read(input);
          if (entered !== showing.get(setting.member)) draft.set(setting.member, entered);
        }
        return draft;
      };
      const load = async (draft) => {
        const reply = await send({ action: "read" });
        if (!form.isConnected) return;
        if (!reply.ok || !reply.settings) {
          report(reply.error ?? say("The settings cannot be read."), true);
          return;
        }
        instance = reply.instance;
        render(reply.settings, draft);
      };
      keep?.addEventListener("click", () => {
        const keepSettings = this.host.keepSettings?.bind(this.host);
        if (busy || !instance || !keepSettings) return;
        const values = Object.fromEntries(shown.map((setting) => [setting.member, setting.value]));
        busy = true;
        keep.disabled = true;
        report(say("Keeping in the project\u2026"));
        void (async () => {
          try {
            const answer = (await keepSettings(instance, values)).body;
            if (answer?.ok)
              report(answer.kept?.length ? say("Kept in the project.") : say("The project already has these values."));
            else report(answer?.error ?? say("The values could not be kept in the project."), true);
          } catch {
            report(say("The values could not be kept in the project."), true);
          } finally {
            busy = false;
            keep.disabled = shown.length === 0;
          }
        })();
      });
      form.addEventListener("submit", (event) => {
        event.preventDefault();
        if (busy || !form.isConnected) return;
        const changes = {};
        const expected = {};
        inputs.forEach((input) => input.removeAttribute("aria-invalid"));
        const draft = drafted();
        for (const setting of shown) {
          const entered = draft.get(setting.member);
          if (entered === void 0) continue;
          changes[setting.member] = entered;
          expected[setting.member] = setting.value;
        }
        if (Object.keys(changes).length === 0) {
          report(say("There are no changes to apply."));
          return;
        }
        busy = true;
        apply.disabled = true;
        report(say("Applying\u2026"));
        void (async () => {
          try {
            const reply = await send({ action: "apply", changes, expected });
            if (!form.isConnected) return;
            if (reply.ok && reply.settings) {
              instance = reply.instance ?? instance;
              render(reply.settings, /* @__PURE__ */ new Map());
              report(say("Applied"));
              cancel.textContent = say("Close");
              return;
            }
            if (reply.changed) await load(drafted());
            const input = reply.field ? inputs.get(reply.field) : void 0;
            input?.setAttribute("aria-invalid", "true");
            input?.focus();
            report(reply.error ?? say("The settings were not applied."), true);
          } catch {
            report(`${say("The runtime cannot be reached.")} ${say("Check the values before another change.")}`, true);
          } finally {
            busy = false;
            apply.disabled = shown.length === 0;
          }
        })();
      });
      try {
        await load(/* @__PURE__ */ new Map());
      } catch {
        report(say("The runtime cannot be reached."), true);
      }
    }
  };

  // src/hmiBuilder/display/operate.ts
  var Operation = class {
    constructor(container, host2, page, bundle, redraw, liveAt, sessionChanged = () => void 0, sessionSlot, alarmMark) {
      this.host = host2;
      this.bundle = bundle;
      this.redraw = redraw;
      /** Popups' command surfaces, which hear the same command events (§4.9). */
      this.others = /* @__PURE__ */ new Set();
      this.overlay = new Overlay(container, host2);
      this.formats = page.formats;
      this.session = new SessionControl(
        host2,
        this.overlay,
        () => {
          this.redraw();
          sessionChanged();
        },
        sessionSlot
      );
      this.settings = new EquipmentSettings(host2, this.overlay, this.session);
      this.commands = new CommandSurface(host2, page, bundle, this.session, this.overlay, redraw, liveAt);
      this.alarms = new AlarmActions(host2, this.session, this.overlay, redraw, alarmMark);
    }
    /** Reads the session the page opened with. */
    async start() {
      await this.session.start();
    }
    /** Without a session the controls cannot be used (§12.4). */
    get readOnly() {
      return this.session.readOnly;
    }
    /** The latest outcome on each control. */
    states() {
      return this.commands.states();
    }
    /** The values being entered on controls. */
    drafts() {
      return this.commands.drafts();
    }
    /** The page's controls the signed-in role may not use (§5.9 item 5). */
    locked() {
      return this.commands.locked();
    }
    /** A command surface for a popup, sharing the session and the overlay (§4.9). */
    popupSurface(popup, redraw, liveAt) {
      const page = popup.name.startsWith("faceplate:") ? popup.name : `popup:${popup.name}`;
      const surface = new CommandSurface(
        this.host,
        {
          name: page,
          // A popup laid out for a phone display changes its model as the window does (§4 item 11).
          get model() {
            return popup.model;
          },
          roles: popup.roles,
          formats: popup.formats ?? this.formats
        },
        this.bundle,
        this.session,
        this.overlay,
        redraw,
        liveAt
      );
      this.others.add(surface);
      return surface;
    }
    /** Forgets a closed popup's commands. */
    closePopupSurface(surface) {
      this.others.delete(surface);
    }
    /** A stream message about the session or a command; whether it was one. */
    receive(message) {
      let handled = false;
      if ("session" in message) {
        handled = true;
        this.session.receive(message.session);
      }
      if (typeof message.bundle === "string") {
        handled = true;
        if (message.bundle !== this.bundle) this.overlay.showReload();
      }
      if (message.command) {
        handled = true;
        const command = message.command;
        if (!this.commands.receive(command) && !this.alarms.receive(command)) {
          for (const other of this.others) if (other.receive(command)) break;
        }
      }
      if (handled) this.redraw();
      return handled;
    }
    /** A click on a drawn object; `option` is the mode or option clicked inside it. */
    click(objectId, option) {
      this.commands.click(objectId, option);
    }
    /** A press on a drawn object at a point of the page; whether it started dragging a slider. */
    press(objectId, at) {
      return this.commands.press(objectId, at);
    }
    /** The pointer moved while a slider is dragged. */
    drag(at) {
      this.commands.drag(at);
    }
    /** The pointer was released: a dragged slider writes its value. */
    release(at) {
      this.commands.release(at);
    }
  };

  // src/hmiBuilder/drawing/symbols/style.ts
  var LINE = {
    stroke: token("muted"),
    "stroke-width": 2,
    "stroke-linejoin": "round",
    "stroke-linecap": "round",
    "vector-effect": "non-scaling-stroke"
  };
  var BODY = token("raised");
  var FILLED = token("muted");
  var MOVING = token("text");
  var STILL = token("muted");
  var LIQUID = ACCENT_UP;
  var HATCH = `url(#${UNKNOWN_HATCH})`;
  function round2(value) {
    return Math.round(value * 100) / 100;
  }

  // src/hmiBuilder/drawing/symbols/motion.ts
  var SPIN_PERIOD_MS = 2e3;
  function observed(value) {
    return value !== void 0 && value.staleMs === void 0 && (value.state === "confirmed" || value.state === "estimated");
  }
  function turnDelayMs(nowMs) {
    return Math.floor(nowMs ?? 0) % SPIN_PERIOD_MS;
  }

  // src/hmiBuilder/drawing/symbols/reading.ts
  function on(value) {
    return value !== void 0 && value.state !== "unknown" && isOn(value.value);
  }
  function turning(value, frame) {
    return on(value) && observed(value) ? { delayMs: turnDelayMs(frame.nowMs) } : void 0;
  }
  var readRunning = (value, frame, faulted) => {
    const running = value("running");
    const runs = on(running);
    const word = running ? say(runs ? "Running" : "Stopped") : "";
    return {
      state: faulted ? "fault" : running ? runs ? "running" : "stopped" : void 0,
      word: faulted ? say("Fault") : word,
      fault: faulted,
      view: { unknown: false, turning: turning(running, frame) }
    };
  };
  function shownNumber(value, object) {
    const number = Number(value?.value);
    if (value === void 0 || value.value === null || !Number.isFinite(number)) return void 0;
    const text2 = formatValue(number, { decimals: object.decimals });
    return object.unit ? `${text2} ${object.unit}` : text2;
  }
  function runningStates(extra = () => ({})) {
    const state5 = (id, name, running, flags = {}) => {
      const set = Object.keys(flags);
      return {
        id,
        name,
        values: { running, fault: false, manual: false, "out-of-service": false, ...extra(running), ...flags },
        needs: set.length > 0 ? set : ["running"]
      };
    };
    return [
      state5("running", "Running", true),
      state5("stopped", "Stopped", false),
      state5("fault", "Fault", false, { fault: true }),
      state5("manual", "Manual", true, { manual: true }),
      state5("out-of-service", "Out of service", false, { "out-of-service": true })
    ];
  }
  function percentWord(value) {
    const number = Number(value?.value);
    if (value === void 0 || value.value === null || !Number.isFinite(number)) return void 0;
    return say("{value} %", { value: formatValue(Math.round(number), {}) });
  }
  function readRunningWith(property, percent) {
    return (value, frame, faulted, object) => {
      const reading = readRunning(value, frame, faulted, object);
      if (reading.state !== "running") return reading;
      const shown = percent ? percentWord(value(property)) : shownBoundNumber(value, property, frame, object);
      return shown ? { ...reading, word: shown } : reading;
    };
  }
  function readNumbers(...properties) {
    return (value, frame, faulted, object) => {
      const shown = properties.map((property) => shownBoundNumber(value, property, frame, object)).filter((text2) => text2 !== void 0);
      return {
        state: faulted ? "fault" : void 0,
        word: faulted ? say("Fault") : shown.join(" \xB7 "),
        fault: faulted,
        view: { unknown: false }
      };
    };
  }
  function shownBoundNumber(value, property, frame, object) {
    return shownNumber(value(property), withValueFormat(object, frame, property));
  }

  // src/hmiBuilder/drawing/symbols/valve.ts
  var AXIS = 44;
  var MIDDLE = 32;
  var BODY_PATH = `M6 32 L${MIDDLE} ${AXIS} L6 56 Z M58 32 L${MIDDLE} ${AXIS} L58 56 Z`;
  var STUBS_PATH = `M0 ${AXIS} H6 M58 ${AXIS} H64`;
  function state(id, name, open, closed, flags = {}) {
    const set = Object.keys(flags);
    const needs = set.length > 0 ? set : open || closed ? ["open|closed"] : ["open", "closed"];
    return { id, name, values: { open, closed, fault: false, manual: false, "out-of-service": false, ...flags }, needs };
  }
  var VALVE = {
    properties: ["open", "closed", "fault", "manual", "out-of-service"],
    deciding: ["fault", "open", "closed"],
    sample: "open",
    read: (value, _frame, faulted) => readFeedback(value("open"), value("closed"), faulted),
    states: [
      state("open", "Open", true, false),
      state("closed", "Closed", false, true),
      state("moving", "Moving", false, false),
      state("fault", "Fault", false, true, { fault: true }),
      state("manual", "Manual", true, false, { manual: true }),
      state("out-of-service", "Out of service", false, true, { "out-of-service": true })
    ],
    draw: (view) => {
      const angle = 90 * (1 - (view.opening ?? 0));
      return [
        el("path", { d: STUBS_PATH, fill: "none", ...LINE }),
        el("path", { "data-part": "stem", d: `M${MIDDLE} 36 V22`, fill: "none", ...LINE }),
        el("rect", { "data-part": "actuator", x: 21, y: 10, width: 22, height: 12, rx: 3, fill: BODY, ...LINE }),
        el("path", {
          "data-part": "body",
          "data-filled": String(view.filled === true),
          d: BODY_PATH,
          fill: view.unknown ? HATCH : view.filled ? FILLED : BODY,
          ...LINE
        }),
        el("circle", { "data-part": "ball", cx: MIDDLE, cy: AXIS, r: 8, fill: BODY, ...LINE }),
        ...view.unknown ? [] : [
          el("rect", {
            "data-part": "bore",
            "data-angle": angle,
            x: MIDDLE - 7,
            y: AXIS - 2,
            width: 14,
            height: 4,
            rx: 2,
            fill: MOVING,
            transform: angle === 0 ? void 0 : `rotate(${angle} ${MIDDLE} ${AXIS})`
          })
        ]
      ];
    }
  };
  function readFeedback(open, closed, faulted, ends = { open: "Open", closed: "Closed" }) {
    let stands;
    if (open && closed) stands = on(open) ? on(closed) ? "both" : "open" : on(closed) ? "closed" : "moving";
    else if (open) stands = on(open) ? "open" : "closed";
    else if (closed) stands = on(closed) ? "closed" : "open";
    const fault = faulted || stands === "both";
    const words = { open: ends.open, closed: ends.closed, moving: "Moving", both: "Fault" };
    const opening = stands === "open" ? 1 : stands === "closed" ? 0 : stands ? 0.5 : void 0;
    return {
      state: fault ? "fault" : stands,
      word: fault ? say("Fault") : stands ? say(words[stands]) : "",
      fault,
      view: { unknown: false, opening, filled: stands === "closed" }
    };
  }

  // src/hmiBuilder/drawing/symbols/controlValve.ts
  var TRAVEL = 13;
  var ACTUATOR = 20;
  function state2(id, name, position2, flags = {}, demand = position2) {
    const set = Object.keys(flags);
    const needs = set.length > 0 ? set : demand !== position2 ? ["position", "demand"] : ["position"];
    return {
      id,
      name,
      values: { position: position2, demand, fault: false, manual: false, "out-of-service": false, ...flags },
      needs
    };
  }
  function plugTop(lift) {
    return AXIS - 8 - TRAVEL * Math.min(1, Math.max(0, lift));
  }
  var CONTROL_VALVE = {
    properties: ["position", "fault", "manual", "out-of-service", "demand"],
    deciding: ["fault", "position"],
    sample: "partly-open",
    read: (value, _frame, faulted) => readPosition(value("position"), value("demand"), faulted),
    rules: [{ part: "demand", travel: "demand" }],
    states: [
      state2("closed", "Closed", 0),
      state2("partly-open", "60 %", 60),
      state2("moving", "Moving", 40, {}, 70),
      state2("open", "Open", 100),
      state2("fault", "Fault", 60, { fault: true }),
      state2("manual", "Manual", 60, { manual: true }),
      state2("out-of-service", "Out of service", 0, { "out-of-service": true })
    ],
    draw: (view) => {
      const lift = Math.min(1, Math.max(0, view.opening ?? 0));
      const top = plugTop(lift);
      const demand = view.unknown ? void 0 : view.parts?.demand?.travel;
      return [
        // The positioner first, so the stem and the plug lie over its link.
        ...view.variant === "positioner" ? [
          el("g", { "data-part": "positioner" }, [
            el("path", { d: `M${MIDDLE} 27 H42`, fill: "none", ...LINE }),
            el("rect", { x: 42, y: 22, width: 14, height: 10, rx: 2, fill: BODY, ...LINE })
          ])
        ] : [],
        el("path", { d: STUBS_PATH, fill: "none", ...LINE }),
        el("path", {
          "data-part": "body",
          "data-filled": String(view.filled === true),
          d: BODY_PATH,
          fill: view.unknown ? HATCH : view.filled ? FILLED : BODY,
          ...LINE
        }),
        el("path", {
          "data-part": "stem",
          d: `M${MIDDLE} ${view.unknown ? AXIS - 8 : round2(top)} V${ACTUATOR}`,
          fill: "none",
          ...LINE
        }),
        el("path", { "data-part": "actuator", d: `M15 ${ACTUATOR} A17 12 0 0 1 49 ${ACTUATOR} Z`, fill: BODY, ...LINE }),
        ...view.unknown ? [] : [
          el("path", {
            "data-part": "plug",
            "data-lift": round2(lift),
            d: `M${MIDDLE - 4} ${round2(top)} H${MIDDLE + 4} V${round2(top + 3)} Q${MIDDLE + 4} ${round2(top + 8)} ${MIDDLE} ${round2(top + 8)} Q${MIDDLE - 4} ${round2(top + 8)} ${MIDDLE - 4} ${round2(top + 3)} Z`,
            fill: MOVING
          })
        ],
        ...demand !== void 0 ? [
          el("path", {
            "data-part": "demand",
            "data-travel": round2(demand),
            d: `M22 ${round2(plugTop(demand) - 3)} L26.5 ${round2(plugTop(demand))} L22 ${round2(plugTop(demand) + 3)} Z`,
            fill: token("muted")
          })
        ] : []
      ];
    }
  };
  function readPosition(position2, demand, faulted) {
    const travel = Number(position2?.value);
    if (position2 === void 0 || !Number.isFinite(travel)) {
      return {
        state: faulted ? "fault" : void 0,
        word: faulted ? say("Fault") : "",
        fault: faulted,
        view: { unknown: false }
      };
    }
    const percent = Math.min(100, Math.max(0, travel));
    const at = say("{value} %", { value: formatValue(Math.round(percent), {}) });
    const wanted = Number(demand?.value);
    const sent = demand !== void 0 && demand.value !== null && Number.isFinite(wanted) && Math.round(wanted) !== Math.round(percent) ? percentWord(demand) : void 0;
    return {
      state: faulted ? "fault" : percent <= 0 ? "closed" : "open",
      word: faulted ? say("Fault") : sent ? `${at} \u2192 ${sent}` : at,
      fault: faulted,
      view: { unknown: false, opening: percent / 100, filled: percent <= 0 }
    };
  }

  // src/hmiBuilder/drawing/symbols/device.ts
  var DEVICE = {
    properties: ["running", "fault", "manual", "out-of-service"],
    deciding: ["fault", "running"],
    states: runningStates(),
    sample: "running",
    read: readRunning,
    rules: [{ part: "lamp", active: "running" }],
    draw: (view) => [
      el("rect", {
        "data-part": "body",
        x: 8,
        y: 12,
        width: 48,
        height: 40,
        rx: 8,
        fill: view.unknown ? HATCH : BODY,
        ...LINE
      }),
      el("path", {
        "data-part": "panel",
        d: "M18 26 H36 M18 33 H32 M18 40 H36",
        fill: "none",
        ...LINE,
        "stroke-linecap": "round"
      }),
      el("circle", {
        "data-part": "lamp",
        cx: 45,
        cy: 23,
        r: 4,
        fill: view.unknown ? "none" : view.parts?.lamp?.active ? MOVING : STILL,
        ...LINE
      })
    ]
  };

  // src/hmiBuilder/drawing/symbols/dosingPump.ts
  var DOSING_PUMP = {
    properties: ["running", "fault", "manual", "out-of-service", "rate"],
    deciding: ["fault", "running"],
    states: runningStates((running) => ({ rate: running ? { share: 0.6 } : 0 })),
    sample: "running",
    read: readRunningWith("rate", false),
    rules: [{ part: "piston", stroke: "running" }],
    draw: (view) => {
      const stroke = view.parts?.piston?.stroke;
      const paint2 = stroke ? MOVING : STILL;
      return [
        el("path", { "data-part": "suction", d: "M14 45 V64", fill: "none", ...LINE }),
        el("path", { "data-part": "discharge", d: "M14 0 V21", fill: "none", ...LINE }),
        // The way the liquid goes: in from below, out above.
        el("path", {
          "data-part": "flow",
          d: "M10.5 58 L14 53 L17.5 58 Z M10.5 11 L14 6 L17.5 11 Z",
          fill: token("muted")
        }),
        el("rect", {
          "data-part": "cylinder",
          x: 6,
          y: 22,
          width: 34,
          height: 22,
          rx: 4,
          fill: view.unknown ? HATCH : BODY,
          ...LINE
        }),
        ...view.unknown ? [] : [
          el(
            "g",
            {
              "data-part": "piston",
              class: stroke ? "hmi-stroke" : void 0,
              style: stroke ? `animation-delay: -${stroke.delayMs}ms` : void 0
            },
            [
              el("rect", { x: 22, y: 25, width: 4, height: 16, rx: 1, fill: paint2 }),
              el("path", {
                d: "M26 33 H48",
                fill: "none",
                stroke: paint2,
                "stroke-width": 2.5,
                "stroke-linecap": "round",
                "vector-effect": "non-scaling-stroke"
              })
            ]
          )
        ],
        el("rect", { "data-part": "drive", x: 46, y: 25, width: 14, height: 16, rx: 3, fill: BODY, ...LINE })
      ];
    }
  };

  // src/hmiBuilder/drawing/symbols/plant.ts
  function rotor(x, y, radius, view, children, part = "rotor") {
    return el(
      "g",
      {
        "data-part": part,
        class: view.turning ? "hmi-spin" : void 0,
        style: view.turning ? `animation-delay: -${view.turning.delayMs}ms` : void 0
      },
      [el("circle", { cx: x, cy: y, r: radius, fill: "none", stroke: "none" }), ...children]
    );
  }
  var paint = (view) => view.turning ? MOVING : STILL;
  var VARIABLE = el("path", {
    "data-part": "variable",
    d: "M3 61 L59 5 M59 5 L51.3 7.1 M59 5 L56.9 12.7",
    fill: "none",
    ...LINE
  });
  var MACHINE = {
    properties: ["running", "fault", "manual", "out-of-service"],
    deciding: ["fault", "running"],
    sample: "running",
    read: readRunning,
    states: runningStates()
  };
  var FAN = {
    ...MACHINE,
    properties: [...MACHINE.properties, "speed"],
    read: readRunningWith("speed", true),
    states: runningStates((running) => ({ speed: running ? 62 : 0 })),
    draw: (view) => [
      ...view.variant === "variable-speed" ? [VARIABLE] : [],
      el("circle", { "data-part": "housing", cx: 32, cy: 32, r: 26, fill: view.unknown ? HATCH : BODY, ...LINE }),
      ...view.unknown ? [] : [
        rotor(32, 32, 20, view, [
          ...[0, 120, 240].map(
            (angle) => el("ellipse", {
              cx: 32,
              cy: 21,
              rx: 4.5,
              ry: 10,
              fill: paint(view),
              transform: `rotate(${angle} 32 32)`
            })
          ),
          el("circle", { cx: 32, cy: 32, r: 3.5, fill: BODY, ...LINE })
        ])
      ]
    ]
  };
  var BLOWER = {
    ...MACHINE,
    draw: (view) => [
      el("path", { d: "M0 32 H6 M58 32 H64", fill: "none", ...LINE }),
      el("circle", { "data-part": "casing", cx: 32, cy: 32, r: 26, fill: view.unknown ? HATCH : BODY, ...LINE }),
      el("path", { d: "M10 18 L54 26 M10 46 L54 38", fill: "none", ...LINE }),
      ...view.unknown ? [] : [rotor(32, 32, 20, view, [el("circle", { cx: 32, cy: 14, r: 3, fill: paint(view) })])]
    ]
  };
  var AGITATOR = {
    ...MACHINE,
    draw: (view) => [
      el("rect", {
        "data-part": "motor",
        x: 20,
        y: 2,
        width: 24,
        height: 15,
        rx: 3,
        fill: view.unknown ? HATCH : BODY,
        ...LINE
      }),
      text("M", { x: 32, y: 14, fill: token("muted"), "font-size": 11, "font-weight": 600, "text-anchor": "middle" }),
      el("path", {
        "data-part": "shaft",
        d: "M32 17 V41",
        fill: "none",
        stroke: LINE.stroke,
        "stroke-width": 3,
        "stroke-linecap": "round",
        "vector-effect": "non-scaling-stroke"
      }),
      ...view.unknown ? [] : [
        rotor(32, 50, 12, view, [
          ...[0, 90].map(
            (angle) => el("ellipse", {
              cx: 32,
              cy: 50,
              rx: 12,
              ry: 3.5,
              fill: paint(view),
              transform: `rotate(${angle} 32 50)`
            })
          ),
          el("circle", { cx: 32, cy: 50, r: 3, fill: BODY, ...LINE })
        ])
      ]
    ]
  };
  function roller(x, view, part) {
    return rotor(
      x,
      20,
      9,
      view,
      [
        el("path", {
          d: `M${x - 6} 20 H${x + 6} M${x} 14 V26`,
          fill: "none",
          stroke: paint(view),
          "stroke-width": 2,
          "stroke-linecap": "round",
          "vector-effect": "non-scaling-stroke"
        })
      ],
      part
    );
  }
  var CONVEYOR = {
    ...MACHINE,
    draw: (view) => [
      el("path", { "data-part": "legs", d: "M14 29 L10 39 M82 29 L86 39", fill: "none", ...LINE }),
      el("rect", {
        "data-part": "belt",
        x: 4,
        y: 10,
        width: 88,
        height: 20,
        rx: 10,
        fill: view.unknown ? HATCH : BODY,
        ...LINE
      }),
      el("circle", { cx: 14, cy: 20, r: 9, fill: BODY, ...LINE }),
      el("circle", { cx: 82, cy: 20, r: 9, fill: BODY, ...LINE }),
      ...view.unknown ? [] : [roller(14, view, "rotor"), roller(82, view, "rotor-2")]
    ]
  };
  function standing(id, name, open, closed, extra = {}, flags = {}) {
    const set = Object.keys(flags);
    return {
      id,
      name,
      values: {
        open,
        closed,
        fault: false,
        manual: false,
        "out-of-service": false,
        ...extra,
        ...flags
      },
      needs: set.length > 0 ? set : ["open|closed"]
    };
  }
  var STANDING = (extra = () => ({})) => [
    standing("open", "Open", true, false, extra(true)),
    standing("closed", "Closed", false, true, extra(false)),
    standing("moving", "Moving", false, false, extra(false)),
    standing("fault", "Fault", false, true, extra(false), { fault: true }),
    standing("manual", "Manual", true, false, extra(true), { manual: true }),
    standing("out-of-service", "Out of service", false, true, extra(false), { "out-of-service": true })
  ];
  var POSITIONED = ["open", "closed", "fault", "manual", "out-of-service"];
  var DAMPER = {
    properties: [...POSITIONED, "position"],
    deciding: ["fault", "open", "closed", "position"],
    sample: "open",
    states: STANDING((open) => ({ position: { share: open ? 1 : 0 } })).map(
      (state5) => state5.id === "moving" ? { ...state5, values: { ...state5.values, position: { share: 0.5 } } } : state5
    ),
    read: (value, frame, faulted, object) => {
      const position2 = value("position");
      if (!position2) return readFeedback(value("open"), value("closed"), faulted);
      const number = Number(position2.value);
      const share = Number.isFinite(number) ? Math.min(1, Math.max(0, number / 100)) : 0;
      const numbers = readNumbers("position")(value, frame, faulted, object);
      return {
        ...numbers,
        word: faulted ? numbers.word : percentWord(position2) ?? "",
        view: { unknown: false, opening: share }
      };
    },
    draw: (view) => {
      const angle = round2(90 * (1 - (view.opening ?? 0)));
      return [
        el("path", { d: "M0 32 H4 M60 32 H64", fill: "none", ...LINE }),
        el("rect", {
          "data-part": "duct",
          x: 4,
          y: 14,
          width: 56,
          height: 36,
          rx: 2,
          fill: view.unknown ? HATCH : BODY,
          ...LINE
        }),
        ...view.unknown ? [] : [
          el("path", {
            "data-part": "blade",
            "data-angle": angle,
            d: `M${MIDDLE - 15} 32 H${MIDDLE + 15}`,
            fill: "none",
            stroke: MOVING,
            "stroke-width": 3.5,
            "stroke-linecap": "round",
            "vector-effect": "non-scaling-stroke",
            transform: angle === 0 ? void 0 : `rotate(${angle} ${MIDDLE} 32)`
          })
        ],
        el("circle", { cx: MIDDLE, cy: 32, r: 3, fill: BODY, ...LINE })
      ];
    }
  };
  var CYLINDER = {
    properties: POSITIONED,
    deciding: ["fault", "open", "closed"],
    sample: "closed",
    states: STANDING(),
    read: (value, _frame, faulted) => readFeedback(value("open"), value("closed"), faulted, { open: "Extended", closed: "Retracted" }),
    draw: (view) => {
      const travel = view.opening ?? 0;
      return [
        el("rect", {
          "data-part": "barrel",
          x: 4,
          y: 8,
          width: 52,
          height: 24,
          rx: 3,
          fill: view.unknown ? HATCH : BODY,
          ...LINE
        }),
        el("path", { d: "M12 8 V4 M48 8 V4", fill: "none", ...LINE }),
        ...view.unknown ? [] : [
          el(
            "g",
            {
              "data-part": "rod",
              "data-travel": travel,
              transform: travel === 0 ? void 0 : `translate(${round2(36 * travel)} 0)`
            },
            [
              el("rect", { x: 8, y: 11, width: 5, height: 18, rx: 1, fill: MOVING }),
              el("rect", { x: 13, y: 18, width: 43, height: 4, rx: 1, fill: MOVING })
            ]
          )
        ]
      ];
    }
  };
  var MOTOR_VALVE = {
    properties: POSITIONED,
    deciding: ["fault", "open", "closed"],
    sample: "open",
    states: STANDING(),
    read: (value, _frame, faulted) => readFeedback(value("open"), value("closed"), faulted),
    draw: (view) => [
      el("path", { d: STUBS_PATH, fill: "none", ...LINE }),
      el("path", { "data-part": "stem", d: `M${MIDDLE} ${AXIS} V23`, fill: "none", ...LINE }),
      el("g", { "data-part": "motor" }, [
        el("circle", { cx: MIDDLE, cy: 13, r: 10, fill: BODY, ...LINE }),
        text("M", {
          x: MIDDLE,
          y: 17.5,
          fill: token("muted"),
          "font-size": 12,
          "font-weight": 600,
          "text-anchor": "middle"
        })
      ]),
      el("path", {
        "data-part": "body",
        "data-filled": String(view.filled === true),
        d: BODY_PATH,
        fill: view.unknown ? HATCH : view.filled ? FILLED : BODY,
        ...LINE
      })
    ]
  };
  var WEIGH_SCALE = {
    properties: ["value", "fault"],
    deciding: ["fault", "value"],
    sample: "weighing",
    states: [
      { id: "weighing", name: "Weighing", values: { value: { share: 0.6 }, fault: false }, needs: ["value"] },
      { id: "fault", name: "Fault", values: { value: { share: 0.6 }, fault: true }, needs: ["fault"] }
    ],
    read: readNumbers("value"),
    draw: (view) => [
      el("rect", {
        "data-part": "platform",
        x: 6,
        y: 26,
        width: 52,
        height: 7,
        rx: 2,
        fill: view.unknown ? HATCH : BODY,
        ...LINE
      }),
      el("rect", { "data-part": "load-cell", x: 27, y: 33, width: 10, height: 13, rx: 1, fill: MOVING }),
      el("path", { "data-part": "base", d: "M12 60 L18 46 H46 L52 60 Z", fill: BODY, ...LINE })
    ]
  };

  // src/hmiBuilder/drawing/symbols/electrical.ts
  var WAVE = "q3 -4 6 0 t6 0";
  function converter(view, input) {
    return [
      el("path", { "data-part": "terminals", d: "M32 0 V12 M32 52 V64", fill: "none", ...LINE }),
      el("rect", {
        "data-part": "converter",
        x: 12,
        y: 12,
        width: 40,
        height: 40,
        rx: 2,
        fill: view.unknown ? HATCH : BODY,
        ...LINE
      }),
      el("path", { d: "M12 52 L52 12", fill: "none", ...LINE, "stroke-width": 1.5 }),
      input,
      el("path", {
        "data-part": "output",
        d: `M34 41 ${WAVE}`,
        fill: "none",
        ...LINE,
        stroke: paint(view),
        "stroke-linecap": "round"
      })
    ];
  }
  var VFD = {
    properties: ["running", "fault", "manual", "out-of-service", "frequency"],
    deciding: ["fault", "running"],
    sample: "running",
    states: runningStates((running) => ({ frequency: running ? { share: 0.8 } : 0 })),
    read: readRunningWith("frequency", false),
    draw: (view) => converter(
      view,
      el("path", { "data-part": "input", d: `M18 23 ${WAVE}`, fill: "none", ...LINE, "stroke-linecap": "round" })
    )
  };
  var runningDrive = readRunningWith("speed", false);
  var readDrive = (value, frame, faulted, object) => {
    const reading = runningDrive(value, frame, faulted, object);
    const ready = value("ready");
    if (faulted || reading.state === "running" || ready === void 0) return reading;
    return on(ready) ? { ...reading, state: "ready", word: say("Ready") } : { ...reading, state: "not-ready", word: say("Not ready") };
  };
  var DRIVE = {
    properties: ["running", "ready", "fault", "manual", "out-of-service", "speed"],
    deciding: ["fault", "running", "ready"],
    sample: "running",
    states: [
      ...runningStates((running) => ({ ready: true, speed: running ? { share: 0.6 } : 0 })),
      {
        id: "not-ready",
        name: "Not ready",
        values: { running: false, ready: false, fault: false, manual: false, "out-of-service": false, speed: 0 },
        needs: ["ready"]
      }
    ],
    read: readDrive,
    draw: (view) => converter(
      view,
      el("path", {
        "data-part": "input",
        d: "M18 21 H30 M18 25 H30",
        fill: "none",
        ...LINE,
        "stroke-linecap": "round"
      })
    )
  };
  function contact(view, closed, mark) {
    return [
      el("path", { "data-part": "terminals", d: "M32 0 V22 M32 46 V64", fill: "none", ...LINE }),
      el("circle", { cx: 32, cy: 46, r: 2, fill: view.unknown ? HATCH : BODY, ...LINE }),
      el("path", {
        "data-part": "contact",
        "data-closed": String(closed),
        d: closed ? "M32 46 L32 22" : "M32 46 L20 25",
        fill: "none",
        ...LINE,
        stroke: closed && !view.unknown ? MOVING : STILL,
        "stroke-width": 3,
        "stroke-linecap": "round"
      }),
      mark
    ];
  }
  function readSwitching(value, faulted) {
    const closed = value("closed");
    const shut = on(closed);
    return {
      state: faulted ? "fault" : closed ? shut ? "closed" : "open" : void 0,
      word: faulted ? say("Fault") : closed ? say(shut ? "Closed" : "Open") : "",
      fault: faulted,
      view: { unknown: false, form: shut ? "closed" : "open" }
    };
  }
  var switchingStates = (extra = {}) => [
    { id: "closed", name: "Closed", values: { closed: true, ...extra }, needs: ["closed"] },
    { id: "open", name: "Open", values: { closed: false, ...extra }, needs: ["closed"] }
  ];
  var CONTACTOR = {
    properties: ["closed", "fault"],
    deciding: ["fault", "closed"],
    sample: "closed",
    states: [
      ...switchingStates({ fault: false }),
      { id: "fault", name: "Fault", values: { closed: false, fault: true }, needs: ["fault"] }
    ],
    read: (value, _frame, faulted) => readSwitching(value, faulted),
    draw: (view) => contact(
      view,
      view.form === "closed",
      el("path", { "data-part": "arc", d: "M32 14 A4 4 0 0 0 32 22", fill: "none", ...LINE })
    )
  };
  var BREAKER = {
    properties: ["closed", "tripped"],
    deciding: ["tripped", "closed"],
    sample: "closed",
    states: [
      ...switchingStates({ tripped: false }),
      { id: "tripped", name: "Tripped", values: { closed: false, tripped: true }, needs: ["tripped"] }
    ],
    read: (value, _frame, faulted) => {
      if (!on(value("tripped"))) return readSwitching(value, faulted);
      return { state: "tripped", word: say("Tripped"), fault: true, view: { unknown: false, form: "open" } };
    },
    draw: (view) => contact(
      view,
      view.form === "closed",
      el("path", { "data-part": "cross", d: "M28.5 18.5 L35.5 25.5 M35.5 18.5 L28.5 25.5", fill: "none", ...LINE })
    )
  };

  // src/hmiBuilder/drawing/symbols/vessels.ts
  function outline({ left, right, top, bottom }) {
    return `M${left} ${top} V${bottom - 3} Q${left} ${bottom} ${left + 3} ${bottom} H${right - 3} Q${right} ${bottom} ${right} ${bottom - 3} V${top}`;
  }
  function vesselOutline(walls) {
    return `${outline(walls)} Z`;
  }
  function roundedRectOutline({ x, y, width, height, rx }) {
    const [right, bottom] = [x + width, y + height];
    const corner = (toX, toY) => `A${rx} ${rx} 0 0 1 ${toX} ${toY}`;
    return `M${x + rx} ${y} H${right - rx} ${corner(right, y + rx)} V${bottom - rx} ${corner(right - rx, bottom)} H${x + rx} ${corner(x, bottom - rx)} V${y + rx} ${corner(x + rx, y)} Z`;
  }
  function openVessel(walls, part, level, unknown) {
    const { left, right, top, bottom } = walls;
    const inside = { x: left + 1, y: top + 1, width: right - left - 2, height: bottom - top - 2 };
    const nodes = [
      el("path", { "data-part": "body", d: outline(walls), fill: unknown ? HATCH : BODY, stroke: "none" })
    ];
    if (!unknown && level !== void 0) {
      const height = round2(inside.height * level);
      nodes.push(
        el("rect", {
          "data-part": part,
          "data-level": round2(level),
          x: inside.x,
          y: round2(inside.y + inside.height - height),
          width: inside.width,
          height,
          fill: LIQUID
        })
      );
    }
    nodes.push(
      el("path", {
        "data-part": "walls",
        d: `${outline(walls)} M${left - 4} ${top} H${left} M${right} ${top} H${right + 4}`,
        fill: "none",
        ...LINE
      })
    );
    return nodes;
  }
  function roundedLiquid(part, box, level, radius) {
    if (level === void 0 || level <= 0) return [];
    const height = round2(box.height * level);
    const top = round2(box.y + box.height - height);
    const bottom = box.y + box.height;
    const r = Math.min(radius, height);
    const [left, right] = [box.x, box.x + box.width];
    const d = `M${left} ${top} H${right} V${round2(bottom - r)} Q${right} ${bottom} ${round2(right - r)} ${bottom} H${round2(left + r)} Q${left} ${bottom} ${left} ${round2(bottom - r)} Z`;
    return [el("path", { "data-part": part, "data-level": round2(level), d, fill: LIQUID })];
  }

  // src/hmiBuilder/drawing/symbols/tank.ts
  var WALLS = { left: 8, right: 56, top: 8, bottom: 54 };
  function levelStates(property = "level") {
    const state5 = (id, name, share) => ({
      id,
      name,
      values: { [property]: { share } },
      needs: [property]
    });
    return [state5("low", "Low", 0.15), state5("half", "Half", 0.5), state5("high", "High", 0.9)];
  }
  var TANK = {
    properties: ["level"],
    deciding: ["level"],
    states: levelStates(),
    sample: "half",
    read: readNumbers("level"),
    rules: [{ part: "liquid", level: "level" }],
    outline: vesselOutline(WALLS),
    draw: (view) => [
      ...openVessel(WALLS, "liquid", view.parts?.liquid?.level, view.unknown),
      el("path", { "data-part": "inlet", d: "M20 0 V14", fill: "none", ...LINE }),
      el("path", { "data-part": "outlet", d: "M57 46 H64", fill: "none", ...LINE })
    ]
  };

  // src/hmiBuilder/drawing/symbols/gravityTank.ts
  var WALLS2 = { left: 8, right: 56, top: 8, bottom: 52 };
  var GRAVITY_TANK = {
    properties: ["level"],
    deciding: ["level"],
    states: levelStates(),
    sample: "half",
    read: readNumbers("level"),
    rules: [{ part: "liquid", level: "level" }],
    outline: vesselOutline(WALLS2),
    draw: (view) => [
      ...openVessel(WALLS2, "liquid", view.parts?.liquid?.level, view.unknown),
      el("path", { "data-part": "inlet", d: "M20 0 V14", fill: "none", ...LINE }),
      // The bottom outlet and its orifice: two short bars across the pipe.
      el("path", { "data-part": "outlet", d: "M32 53 V64 M28.5 57.5 H35.5 M28.5 60 H35.5", fill: "none", ...LINE })
    ]
  };

  // src/hmiBuilder/drawing/symbols/instrument.ts
  function bubble(x, letters, unknown, part = "bubble") {
    return [
      el("circle", { "data-part": part, cx: x, cy: 24, r: 20, fill: unknown ? HATCH : BODY, ...LINE }),
      text(letters, {
        "data-part": "letters",
        x,
        y: 29,
        fill: token("text"),
        "font-size": 14,
        "font-weight": 600,
        "text-anchor": "middle"
      })
    ];
  }
  function instrument(letters) {
    return {
      properties: ["value", "fault"],
      deciding: ["fault", "value"],
      states: [
        { id: "measuring", name: "Measuring", values: { value: { share: 0.6 }, fault: false }, needs: ["value"] },
        { id: "fault", name: "Fault", values: { value: { share: 0.6 }, fault: true }, needs: ["fault"] }
      ],
      sample: "measuring",
      read: readNumbers("value"),
      draw: (view) => bubble(24, letters, view.unknown)
    };
  }
  var readPair = readNumbers("a", "b");
  var SENSOR_PAIR = {
    properties: ["a", "b", "disagree"],
    deciding: ["a", "b", "disagree"],
    states: [
      { id: "agree", name: "Agree", values: { a: { share: 0.6 }, b: { share: 0.61 }, disagree: false }, needs: ["a|b"] },
      {
        id: "disagree",
        name: "Disagree",
        values: { a: { share: 0.6 }, b: { share: 0.75 }, disagree: true },
        needs: ["disagree"]
      }
    ],
    sample: "agree",
    // A disagreement is a fault of the measurement: its word, in the alarm colour, with its sign.
    read: (value, frame, faulted, object) => on(value("disagree")) ? { state: "fault", word: say("Disagree"), fault: true, view: { unknown: false } } : readPair(value, frame, faulted, object),
    rules: [{ part: "disagreement", alarm: "disagree" }],
    draw: (view) => {
      const disagree = view.parts?.disagreement?.alarm === true;
      const mark = disagree ? "M50 21 H62 M50 27 H62 M53 32 L59 16" : "M50 21 H62 M50 27 H62";
      return [
        ...bubble(24, "A", view.unknown, "bubble"),
        ...bubble(88, "B", view.unknown, "bubble-b"),
        el("path", {
          "data-part": disagree ? "disagreement" : "agreement",
          d: mark,
          fill: "none",
          ...LINE,
          stroke: disagree ? token("alarm") : token("muted"),
          "stroke-width": disagree ? 2.5 : 2
        })
      ];
    }
  };
  function loopOf(tag) {
    const match2 = /^([A-Za-z]+)[\s_-]*([0-9][0-9A-Za-z]*)?/.exec(tag ?? "");
    return { letters: match2?.[1]?.toUpperCase() ?? "IC", number: match2?.[2] ?? "" };
  }
  var readMeasurement = readNumbers("pv");
  var CONTROLLER = {
    properties: ["pv", "sp", "manual"],
    deciding: ["pv", "sp"],
    states: [
      {
        id: "controlling",
        name: "Controlling",
        values: { pv: { share: 0.58 }, sp: { share: 0.62 }, manual: false },
        needs: ["pv"]
      },
      {
        id: "on-setpoint",
        name: "On setpoint",
        values: { pv: { share: 0.62 }, sp: { share: 0.62 }, manual: false },
        needs: ["pv"]
      },
      {
        id: "manual",
        name: "Manual",
        values: { pv: { share: 0.58 }, sp: { share: 0.62 }, manual: true },
        needs: ["manual"]
      }
    ],
    sample: "controlling",
    read: (value, frame, faulted, object) => {
      const reading = readMeasurement(value, frame, faulted, object);
      const [pv, sp] = [shownBoundNumber(value, "pv", frame, object), shownBoundNumber(value, "sp", frame, object)];
      if (faulted || !pv || !sp || pv === sp) return reading;
      const unit = withValueFormat(object, frame, "sp").unit;
      const measured2 = unit && pv.endsWith(` ${unit}`) && sp.endsWith(` ${unit}`) ? pv.slice(0, -unit.length - 1) : pv;
      return { ...reading, word: `${measured2} \u2192 ${sp}` };
    },
    draw: (view) => {
      const { letters, number } = loopOf(view.tag);
      return [
        el("rect", { "data-part": "frame", x: 2, y: 2, width: 44, height: 44, rx: 3, fill: "none", ...LINE }),
        el("circle", { "data-part": "bubble", cx: 24, cy: 24, r: 20, fill: view.unknown ? HATCH : BODY, ...LINE }),
        el("path", { d: "M4 24 H44", fill: "none", ...LINE }),
        text(letters, {
          "data-part": "letters",
          x: 24,
          y: 19.5,
          fill: token("text"),
          "font-size": letters.length > 3 ? 9 : 11,
          "font-weight": 650,
          "text-anchor": "middle"
        }),
        ...number ? [
          text(number, {
            "data-part": "loop",
            x: 24,
            y: 37,
            fill: token("muted"),
            "font-size": number.length > 3 ? 8.5 : 10,
            "font-weight": 600,
            "text-anchor": "middle"
          })
        ] : []
      ];
    }
  };
  var ANALYZER = instrument("AT");
  function switchInstrument(letters) {
    return {
      properties: ["state", "fault"],
      deciding: ["fault", "state"],
      states: [
        { id: "off", name: "Off", values: { state: false, fault: false }, needs: ["state"] },
        { id: "on", name: "On", values: { state: true, fault: false }, needs: ["state"] },
        { id: "fault", name: "Fault", values: { state: false, fault: true }, needs: ["fault"] }
      ],
      sample: "off",
      read: (value, _frame, faulted) => {
        const state5 = value("state");
        return {
          state: faulted ? "fault" : state5 ? on(state5) ? "on" : "off" : void 0,
          word: faulted ? say("Fault") : state5 ? say(on(state5) ? "On" : "Off") : "",
          fault: faulted,
          view: { unknown: false }
        };
      },
      draw: (view) => bubble(24, letters, view.unknown)
    };
  }
  var LEVEL_SWITCH = switchInstrument("LS");
  var PRESSURE_SWITCH = switchInstrument("PS");
  var DIGITAL_SWITCH = {
    ...switchInstrument("XS"),
    draw: (view) => bubble(24, /^([A-Za-z]{1,4})/.exec(view.tag ?? "")?.[1]?.toUpperCase() ?? "XS", view.unknown)
  };

  // src/hmiBuilder/drawing/symbols/link.ts
  var LINE_PATH = "M20 32 H44";
  var NETWORK_LINK = {
    properties: ["connected", "age", "hold", "fallback", "out-of-service"],
    deciding: ["connected"],
    states: [
      {
        id: "connected",
        name: "Connected",
        values: { connected: true, age: 120, hold: false, fallback: false, "out-of-service": false },
        needs: ["connected"]
      },
      {
        id: "hold",
        name: "Hold",
        values: { connected: true, age: 900, hold: true, fallback: false, "out-of-service": false },
        needs: ["hold"]
      },
      {
        id: "lost",
        name: "Lost",
        values: { connected: false, age: 4e3, hold: false, fallback: false, "out-of-service": false },
        needs: ["connected"]
      },
      {
        id: "fallback",
        name: "Fallback",
        values: { connected: false, age: 4e3, hold: false, fallback: true, "out-of-service": false },
        needs: ["fallback"]
      },
      {
        id: "out-of-service",
        name: "Out of service",
        values: { connected: false, age: 4e3, hold: false, fallback: false, "out-of-service": true },
        needs: ["out-of-service"]
      }
    ],
    sample: "connected",
    read: (value, frame, faulted, object) => {
      const connected = value("connected");
      if (connected === void 0) return { word: "", fault: faulted, view: { unknown: false } };
      if (!on(connected)) {
        if (on(value("out-of-service")))
          return { state: "out-of-service", word: say("Off"), fault: faulted, view: { unknown: false, form: "off" } };
        return on(value("fallback")) ? { state: "fallback", word: say("Fallback"), fault: faulted, view: { unknown: false, form: "fallback" } } : { state: "lost", word: say("Lost"), fault: true, view: { unknown: false, form: "lost" } };
      }
      if (on(value("hold")))
        return { state: "hold", word: say("Hold"), fault: faulted, view: { unknown: false, form: "hold" } };
      const age = shownBoundNumber(value, "age", frame, object);
      return {
        state: "connected",
        word: faulted ? say("Fault") : age ? `${say("Connected")} \xB7 ${age}` : say("Connected"),
        fault: faulted,
        view: {
          unknown: false,
          form: "connected",
          turning: observed(connected) ? { delayMs: turnDelayMs(frame.nowMs) } : void 0
        }
      };
    },
    draw: (view) => {
      const stations = [
        el("rect", {
          "data-part": "station",
          x: 4,
          y: 22,
          width: 16,
          height: 20,
          rx: 3,
          fill: view.unknown ? HATCH : BODY,
          ...LINE
        }),
        el("rect", {
          "data-part": "station",
          x: 44,
          y: 22,
          width: 16,
          height: 20,
          rx: 3,
          fill: view.unknown ? HATCH : BODY,
          ...LINE
        })
      ];
      const form = {
        connected: () => [
          el("path", { "data-part": "link", d: LINE_PATH, fill: "none", ...LINE }),
          ...view.turning ? [
            el("path", {
              "data-part": "packets",
              class: "hmi-flow",
              style: `animation-delay: -${view.turning.delayMs % 800}ms`,
              d: LINE_PATH,
              fill: "none",
              stroke: MOVING,
              "stroke-width": 3,
              "stroke-dasharray": "2 6",
              "stroke-linecap": "round",
              "vector-effect": "non-scaling-stroke"
            })
          ] : []
        ],
        hold: () => [
          el("path", { "data-part": "link", d: LINE_PATH, fill: "none", ...LINE }),
          el("path", {
            "data-part": "hold",
            d: "M29.5 26 V38 M34.5 26 V38",
            fill: "none",
            stroke: MOVING,
            "stroke-width": 3,
            "stroke-linecap": "round",
            "vector-effect": "non-scaling-stroke"
          })
        ],
        off: () => [el("path", { "data-part": "link", d: LINE_PATH, fill: "none", ...LINE })],
        lost: () => [
          el("path", { "data-part": "link", d: "M20 32 H27 M37 32 H44", fill: "none", ...LINE }),
          el("path", {
            "data-part": "break",
            d: "M29 28 L35 36 M35 28 L29 36",
            fill: "none",
            stroke: token("alarm"),
            "stroke-width": 2.5,
            "stroke-linecap": "round",
            "vector-effect": "non-scaling-stroke"
          })
        ],
        fallback: () => [
          el("path", { "data-part": "link", d: LINE_PATH, fill: "none", ...LINE, "stroke-dasharray": "3 4" }),
          // The local station's control, turning back on itself.
          el("path", {
            "data-part": "fallback",
            d: "M46 20 C44 9 60 9 58 20 M58 20 L54.5 16.5 M58 20 L60.5 15.5",
            fill: "none",
            stroke: MOVING,
            "stroke-width": 2,
            "stroke-linecap": "round",
            "stroke-linejoin": "round",
            "vector-effect": "non-scaling-stroke"
          })
        ]
      };
      return [
        ...view.unknown || !view.form ? [el("path", { "data-part": "link", d: LINE_PATH, fill: "none", ...LINE })] : form[view.form](),
        ...stations
      ];
    }
  };

  // src/hmiBuilder/drawing/symbols/machines.ts
  function turned(part, x, y, children, angle, spin) {
    if (angle !== void 0)
      return el(
        "g",
        { "data-part": part, "data-angle": round2(angle), transform: `rotate(${round2(angle)} ${x} ${y})` },
        children
      );
    return el(
      "g",
      {
        "data-part": part,
        class: spin ? "hmi-spin" : void 0,
        style: spin ? `animation-delay: -${spin.delayMs}ms` : void 0
      },
      children
    );
  }
  function marker(x, y, length, paint2 = MOVING, width = 2.5) {
    return el("path", {
      d: `M${x} ${y} V${y - length}`,
      fill: "none",
      stroke: paint2,
      "stroke-width": width,
      "stroke-linecap": "round",
      "vector-effect": "non-scaling-stroke"
    });
  }
  function state3(id, name, values) {
    return { id, name, values, needs: [Object.keys(values).join("|")] };
  }
  var readAngle = (value, frame, faulted, object) => {
    const reading = readNumbers("angle")(value, frame, faulted, object);
    return reading.word || faulted ? reading : { ...reading, word: shownBoundNumber(value, "speed", frame, object) ?? "" };
  };
  var MOTOR = {
    properties: ["running", "fault", "manual", "out-of-service"],
    deciding: ["fault", "running"],
    states: runningStates(),
    sample: "running",
    read: readRunning,
    rules: [{ part: "rotor", spin: "running" }],
    draw: (view) => {
      const rotor2 = view.parts?.rotor;
      return [
        // Its shaft leaves to the right.
        el("path", {
          "data-part": "shaft",
          d: "M50 32 H62",
          fill: "none",
          stroke: LINE.stroke,
          "stroke-width": 4,
          "stroke-linecap": "round",
          "vector-effect": "non-scaling-stroke"
        }),
        // IEC 60617: a circle with M, its rotor's mark circling inside it while it runs.
        el("circle", { "data-part": "motor", cx: 28, cy: 32, r: 22, fill: view.unknown ? HATCH : BODY, ...LINE }),
        text("M", { x: 28, y: 38.5, fill: token("muted"), "font-size": 18, "font-weight": 600, "text-anchor": "middle" }),
        ...view.unknown ? [] : [
          turned(
            "rotor",
            28,
            32,
            [
              el("circle", { cx: 28, cy: 32, r: 22, fill: "none", stroke: "none" }),
              el("circle", { cx: 28, cy: 14.5, r: 3, fill: rotor2?.spin ? MOVING : STILL })
            ],
            void 0,
            rotor2?.spin
          )
        ]
      ];
    }
  };
  var SERVO_MOTOR = {
    properties: ["running", "fault", "manual", "out-of-service", "speed", "angle"],
    deciding: ["fault", "running"],
    states: runningStates((running) => ({ speed: running ? { share: 0.5 } : 0, angle: running ? 30 : 0 })),
    sample: "running",
    read: readRunningWith("speed", false),
    rules: [
      { part: "rotor", angle: "angle" },
      { part: "rotor", spin: "running" }
    ],
    draw: (view) => {
      const rotor2 = view.parts?.rotor;
      const moving = rotor2?.angle !== void 0 || rotor2?.spin !== void 0;
      return [
        // The drive (IEC 60617 converter: a box with its diagonal, alternating and direct current).
        el("rect", {
          "data-part": "drive",
          x: 4,
          y: 14,
          width: 30,
          height: 36,
          rx: 3,
          fill: view.unknown ? HATCH : BODY,
          ...LINE
        }),
        el("path", {
          d: "M8 46 L30 18 M9 24 q2 -3 4 0 q2 3 4 0 M22 40 H28 M22 43.5 H28 M34 32 H44 M75 32 H92",
          fill: "none",
          ...LINE
        }),
        // The motor (IEC 60617: a circle with M), its rotor's mark circling inside it.
        el("circle", { "data-part": "motor", cx: 60, cy: 32, r: 15, fill: view.unknown ? HATCH : BODY, ...LINE }),
        text("M", { x: 60, y: 37, fill: token("muted"), "font-size": 14, "font-weight": 600, "text-anchor": "middle" }),
        ...view.unknown ? [] : [
          turned(
            "rotor",
            60,
            32,
            [
              el("circle", { cx: 60, cy: 32, r: 15, fill: "none", stroke: "none" }),
              el("circle", { cx: 60, cy: 21, r: 2.5, fill: moving ? MOVING : STILL })
            ],
            rotor2?.angle,
            rotor2?.spin
          )
        ]
      ];
    }
  };
  var SHAFT = {
    properties: ["angle", "speed"],
    deciding: ["angle", "speed"],
    states: [
      state3("turning", "Turning", { angle: 30, speed: { share: 0.5 } }),
      state3("standing", "Standing", { angle: 0, speed: 0 })
    ],
    sample: "turning",
    read: readAngle,
    rules: [
      { part: "marker", angle: "angle" },
      { part: "marker", spin: "speed" }
    ],
    draw: (view) => {
      const mark = view.parts?.marker;
      return [
        el("path", {
          "data-part": "shaft",
          d: "M2 32 H42",
          fill: "none",
          stroke: LINE.stroke,
          "stroke-width": 4,
          "stroke-linecap": "round",
          "vector-effect": "non-scaling-stroke"
        }),
        el("rect", { "data-part": "bearings", x: 10, y: 24, width: 8, height: 16, rx: 2, fill: BODY, ...LINE }),
        el("rect", { x: 28, y: 24, width: 8, height: 16, rx: 2, fill: BODY, ...LINE }),
        el("circle", { "data-part": "end", cx: 50, cy: 32, r: 11, fill: view.unknown ? HATCH : BODY, ...LINE }),
        ...view.unknown ? [] : [
          turned(
            "marker",
            50,
            32,
            [
              el("circle", { cx: 50, cy: 32, r: 11, fill: "none", stroke: "none" }),
              marker(50, 32, 9, mark ? MOVING : STILL)
            ],
            mark?.angle,
            mark?.spin
          )
        ]
      ];
    }
  };
  var DRUM = {
    properties: ["angle", "position"],
    deciding: ["angle", "position"],
    states: [
      state3("raised", "Raised", { angle: 0, position: { share: 0.2 } }),
      state3("lowered", "Lowered", { angle: 270, position: { share: 0.8 } })
    ],
    sample: "raised",
    read: (value, frame, faulted, object) => ({ ...readNumbers("position")(value, frame, faulted, object) }),
    rules: [
      { part: "spokes", angle: "angle" },
      { part: "load", travel: "position" }
    ],
    draw: (view) => {
      const travel = view.parts?.load?.travel ?? 0.3;
      const top = round2(30 + travel * 22);
      return [
        el("path", { "data-part": "support", d: "M14 3 H50 M32 3 V7", fill: "none", ...LINE }),
        el("circle", { "data-part": "drum", cx: 32, cy: 18, r: 12, fill: view.unknown ? HATCH : BODY, ...LINE }),
        ...view.unknown ? [] : [
          turned(
            "spokes",
            32,
            18,
            [
              marker(32, 18, 10),
              el("path", {
                d: "M32 18 L40.7 23 M32 18 L23.3 23",
                fill: "none",
                stroke: MOVING,
                "stroke-width": 2.5,
                "stroke-linecap": "round",
                "vector-effect": "non-scaling-stroke"
              })
            ],
            view.parts?.spokes?.angle ?? 0
          ),
          el("path", { "data-part": "rope", d: `M44 18 V${top}`, fill: "none", ...LINE }),
          el("rect", {
            "data-part": "load",
            "data-travel": round2(travel),
            x: 35,
            y: top,
            width: 18,
            height: 10,
            rx: 2,
            fill: MOVING
          })
        ]
      ];
    }
  };
  var COUPLING = {
    properties: ["motor-angle", "load-angle"],
    deciding: ["motor-angle", "load-angle"],
    states: [
      state3("twisted", "Twisted", { "motor-angle": 40, "load-angle": 32 }),
      state3("aligned", "Aligned", { "motor-angle": 40, "load-angle": 40 })
    ],
    sample: "twisted",
    read: readNumbers("motor-angle", "load-angle"),
    rules: [
      { part: "motor-marker", angle: "motor-angle" },
      { part: "load-marker", angle: "load-angle" }
    ],
    draw: (view) => [
      el("path", {
        "data-part": "shafts",
        d: "M0 32 H8 M88 32 H96",
        fill: "none",
        stroke: LINE.stroke,
        "stroke-width": 4,
        "vector-effect": "non-scaling-stroke"
      }),
      // The flexible element between the motor's side and the load's.
      el("path", { "data-part": "spring", d: "M32 32 L36 26 L42 38 L48 26 L54 38 L60 26 L64 32", fill: "none", ...LINE }),
      el("circle", { "data-part": "motor-side", cx: 20, cy: 32, r: 12, fill: view.unknown ? HATCH : BODY, ...LINE }),
      el("circle", { "data-part": "load-side", cx: 76, cy: 32, r: 12, fill: view.unknown ? HATCH : BODY, ...LINE }),
      ...view.unknown ? [] : [
        turned("motor-marker", 20, 32, [marker(20, 32, 10)], view.parts?.["motor-marker"]?.angle ?? 0),
        turned("load-marker", 76, 32, [marker(76, 32, 10)], view.parts?.["load-marker"]?.angle ?? 0)
      ]
    ]
  };
  var ENCODER = {
    properties: ["angle"],
    deciding: ["angle"],
    states: [state3("zero", "At 0\xB0", { angle: 0 }), state3("turned", "Turned", { angle: 135 })],
    sample: "turned",
    read: readNumbers("angle"),
    rules: [{ part: "disc", angle: "angle" }],
    draw: (view) => {
      const ticks = Array.from({ length: 12 }, (_, index) => {
        const angle = index * 30 * Math.PI / 180;
        const [inner, outer] = [index === 0 ? 6 : 12, 16];
        return `M${round2(28 + inner * Math.sin(angle))} ${round2(32 - inner * Math.cos(angle))} L${round2(28 + outer * Math.sin(angle))} ${round2(32 - outer * Math.cos(angle))}`;
      }).join(" ");
      return [
        el("path", {
          "data-part": "shaft",
          d: "M0 32 H10",
          fill: "none",
          stroke: LINE.stroke,
          "stroke-width": 4,
          "vector-effect": "non-scaling-stroke"
        }),
        el("circle", { "data-part": "wheel", cx: 28, cy: 32, r: 19, fill: view.unknown ? HATCH : BODY, ...LINE }),
        ...view.unknown ? [] : [
          turned(
            "disc",
            28,
            32,
            [
              el("path", {
                d: ticks,
                fill: "none",
                stroke: MOVING,
                "stroke-width": 1.5,
                "stroke-linecap": "round",
                "vector-effect": "non-scaling-stroke"
              })
            ],
            view.parts?.disc?.angle ?? 0
          )
        ],
        // The read head over the wheel's rim.
        el("rect", { "data-part": "head", x: 43, y: 25, width: 14, height: 14, rx: 2, fill: BODY, ...LINE })
      ];
    }
  };
  var ROTARY_ARM = {
    properties: ["angle"],
    deciding: ["angle"],
    states: [state3("hanging", "Hanging", { angle: 0 }), state3("raised", "Raised", { angle: 60 })],
    sample: "raised",
    read: readNumbers("angle"),
    rules: [{ part: "arm", angle: "angle" }],
    // The joint in the middle, held from the wall at the left, so the arm can turn all the way
    // round within the symbol.
    draw: (view) => [
      el("path", { "data-part": "mount", d: "M5 20 V40 M5 30 H28", fill: "none", ...LINE }),
      // Gravity, against which the joint works.
      el("path", { "data-part": "gravity", d: "M57 44 V60 M53.5 56.5 L57 60 L60.5 56.5", fill: "none", ...LINE }),
      ...view.unknown ? [el("circle", { cx: 32, cy: 30, r: 4, fill: HATCH, ...LINE })] : [
        turned(
          "arm",
          32,
          30,
          [
            el("path", {
              d: "M32 30 V46",
              fill: "none",
              stroke: MOVING,
              "stroke-width": 3,
              "stroke-linecap": "round",
              "vector-effect": "non-scaling-stroke"
            }),
            el("circle", { cx: 32, cy: 50, r: 6, fill: MOVING })
          ],
          view.parts?.arm?.angle ?? 0
        ),
        el("circle", { "data-part": "pivot", cx: 32, cy: 30, r: 4, fill: BODY, ...LINE })
      ]
    ]
  };
  var AXIS_INDICATOR = {
    properties: ["actual", "target"],
    deciding: ["actual", "target"],
    states: [
      state3("on-target", "On target", { actual: 90, target: 90 }),
      state3("following", "Following", { actual: 75, target: 90 })
    ],
    sample: "following",
    // The actual angle, and the target beside it while the axis has not reached it.
    read: (value, frame, faulted, object) => {
      const reading = readNumbers("actual")(value, frame, faulted, object);
      const [actual, target] = [
        shownBoundNumber(value, "actual", frame, object),
        shownBoundNumber(value, "target", frame, object)
      ];
      return !faulted && actual && target && actual !== target ? { ...reading, word: `${actual} \u2192 ${target}` } : reading;
    },
    rules: [
      { part: "actual", angle: "actual" },
      { part: "target", angle: "target" }
    ],
    draw: (view) => {
      const ticks = Array.from({ length: 12 }, (_, index) => {
        const angle = index * 30 * Math.PI / 180;
        return `M${round2(32 + 22 * Math.sin(angle))} ${round2(32 - 22 * Math.cos(angle))} L${round2(32 + 26 * Math.sin(angle))} ${round2(32 - 26 * Math.cos(angle))}`;
      }).join(" ");
      return [
        el("circle", { "data-part": "dial", cx: 32, cy: 32, r: 28, fill: view.unknown ? HATCH : BODY, ...LINE }),
        el("path", { "data-part": "ticks", d: ticks, fill: "none", ...LINE }),
        ...view.unknown ? [] : [
          // The target: a dashed line to a pointer on the rim.
          ...view.parts?.target?.angle !== void 0 ? [
            turned(
              "target",
              32,
              32,
              [
                el("path", { d: "M32 32 V10", fill: "none", ...LINE, "stroke-dasharray": "3 3" }),
                el("path", { d: "M27.5 1 L36.5 1 L32 7.5 Z", fill: token("muted") })
              ],
              view.parts.target.angle
            )
          ] : [],
          turned("actual", 32, 32, [marker(32, 32, 21, MOVING, 3)], view.parts?.actual?.angle ?? 0),
          el("circle", { cx: 32, cy: 32, r: 3.5, fill: MOVING })
        ]
      ];
    }
  };

  // src/hmiBuilder/drawing/symbols/mixer.ts
  var MIXER = {
    properties: ["ratio"],
    deciding: ["ratio"],
    states: [{ id: "mixing", name: "Mixing", values: { ratio: { share: 0.5 } }, needs: ["ratio"] }],
    sample: "mixing",
    read: readNumbers("ratio"),
    draw: (view) => [
      el("path", { "data-part": "pipes", d: "M0 32 H13 M51 32 H64 M24 43 V64", fill: "none", ...LINE }),
      el("rect", {
        "data-part": "body",
        x: 14,
        y: 22,
        width: 36,
        height: 20,
        rx: 4,
        fill: view.unknown ? HATCH : BODY,
        ...LINE
      }),
      el("path", {
        "data-part": "elements",
        d: "M18 32 L22 26 L27 38 L32 26 L37 38 L42 26 L46 32",
        fill: "none",
        ...LINE
      })
    ]
  };

  // src/hmiBuilder/drawing/symbols/process.ts
  var MACHINE2 = {
    properties: ["running", "fault", "manual", "out-of-service"],
    deciding: ["fault", "running"],
    sample: "running"
  };
  var VESSEL_LEFT = 14;
  var VESSEL_RIGHT = 50;
  var HEAD_RX = 18;
  var HEAD_RY = 10;
  var VESSEL_TOP = 4;
  var VESSEL_BOTTOM = 60;
  var VESSEL_OUTLINE = `M${VESSEL_LEFT} 14 A${HEAD_RX} ${HEAD_RY} 0 0 1 ${VESSEL_RIGHT} 14 V50 A${HEAD_RX} ${HEAD_RY} 0 0 1 ${VESSEL_LEFT} 50 Z`;
  function headHalfWidth(y, centre) {
    const along = Math.min(1, Math.abs(y - centre) / HEAD_RY);
    return round2(HEAD_RX * Math.sqrt(1 - along * along));
  }
  function vesselLiquid(level) {
    const surface = round2(VESSEL_BOTTOM - (VESSEL_BOTTOM - VESSEL_TOP) * Math.min(1, Math.max(0, level)));
    if (surface >= 50) {
      const half2 = headHalfWidth(surface, 50);
      return `M${round2(32 - half2)} ${surface} H${round2(32 + half2)} A${HEAD_RX} ${HEAD_RY} 0 0 1 ${round2(32 - half2)} ${surface} Z`;
    }
    const lower = `V50 A${HEAD_RX} ${HEAD_RY} 0 0 1 ${VESSEL_LEFT} 50`;
    if (surface >= 14) return `M${VESSEL_LEFT} ${surface} H${VESSEL_RIGHT} ${lower} Z`;
    const half = headHalfWidth(surface, 14);
    return `M${round2(32 - half)} ${surface} H${round2(32 + half)} A${HEAD_RX} ${HEAD_RY} 0 0 1 ${VESSEL_RIGHT} 14 ${lower} V14 A${HEAD_RX} ${HEAD_RY} 0 0 1 ${round2(32 - half)} ${surface} Z`;
  }
  var VESSEL = {
    properties: ["level"],
    deciding: ["level"],
    states: levelStates(),
    sample: "half",
    read: readNumbers("level"),
    rules: [{ part: "liquid", level: "level" }],
    outline: VESSEL_OUTLINE,
    draw: (view) => {
      const level = view.parts?.liquid?.level;
      return [
        el("path", { "data-part": "nozzles", d: `M32 0 V${VESSEL_TOP} M32 ${VESSEL_BOTTOM} V64`, fill: "none", ...LINE }),
        el("path", { "data-part": "body", d: VESSEL_OUTLINE, fill: view.unknown ? HATCH : BODY, stroke: "none" }),
        ...view.unknown || level === void 0 || level <= 0 ? [] : [el("path", { "data-part": "liquid", "data-level": round2(level), d: vesselLiquid(level), fill: LIQUID })],
        el("path", {
          "data-part": "heads",
          d: `M${VESSEL_LEFT} 14 H${VESSEL_RIGHT} M${VESSEL_LEFT} 50 H${VESSEL_RIGHT}`,
          fill: "none",
          ...LINE,
          "stroke-width": 1,
          "stroke-dasharray": "3 3"
        }),
        el("path", { "data-part": "vessel", d: VESSEL_OUTLINE, fill: "none", ...LINE })
      ];
    }
  };
  var HEAT_EXCHANGER = {
    properties: ["temperature", "fault"],
    deciding: ["fault", "temperature"],
    sample: "working",
    states: [
      { id: "working", name: "Working", values: { temperature: { share: 0.6 }, fault: false }, needs: ["temperature"] },
      { id: "fault", name: "Fault", values: { temperature: { share: 0.6 }, fault: true }, needs: ["fault"] }
    ],
    read: readNumbers("temperature"),
    draw: (view) => [
      el("path", { "data-part": "pipes", d: "M0 32 H10 M54 32 H64", fill: "none", ...LINE }),
      el("circle", { "data-part": "shell", cx: 32, cy: 32, r: 22, fill: view.unknown ? HATCH : BODY, ...LINE }),
      el("path", {
        "data-part": "coil",
        d: "M32 0 V14 L22 20 L42 28 L22 36 L42 44 L32 50 V64",
        fill: "none",
        ...LINE,
        "stroke-linejoin": "round"
      })
    ]
  };
  var FILTER = {
    properties: ["differential-pressure", "clogged", "fault"],
    deciding: ["fault", "clogged", "differential-pressure"],
    sample: "clean",
    states: [
      {
        id: "clean",
        name: "Clean",
        values: { "differential-pressure": { share: 0.2 }, clogged: false, fault: false },
        needs: ["differential-pressure|clogged"]
      },
      {
        id: "clogged",
        name: "Clogged",
        values: { "differential-pressure": { share: 0.9 }, clogged: true, fault: false },
        needs: ["clogged"]
      },
      {
        id: "fault",
        name: "Fault",
        values: { "differential-pressure": { share: 0.2 }, clogged: false, fault: true },
        needs: ["fault"]
      }
    ],
    read: (value, frame, faulted, object) => {
      const numbers = readNumbers("differential-pressure")(value, frame, faulted, object);
      if (faulted || !on(value("clogged"))) return numbers;
      return { state: "clogged", word: say("Clogged"), fault: false, view: { unknown: false, form: "clogged" } };
    },
    draw: (view) => [
      el("path", { "data-part": "pipes", d: "M0 32 H6 M58 32 H64", fill: "none", ...LINE }),
      el("path", {
        "data-part": "housing",
        d: "M6 32 L32 8 L58 32 L32 56 Z",
        fill: view.unknown ? HATCH : BODY,
        ...LINE,
        "stroke-linejoin": "round"
      }),
      el("path", {
        "data-part": "medium",
        d: "M32 10 V54",
        fill: "none",
        ...LINE,
        stroke: view.form === "clogged" ? token("warning") : LINE.stroke,
        "stroke-width": view.form === "clogged" ? 3 : 2,
        "stroke-dasharray": "4 3"
      })
    ]
  };
  var CYCLONE = {
    properties: ["differential-pressure", "fault"],
    deciding: ["fault", "differential-pressure"],
    sample: "working",
    states: [
      {
        id: "working",
        name: "Working",
        values: { "differential-pressure": { share: 0.5 }, fault: false },
        needs: ["differential-pressure"]
      },
      { id: "fault", name: "Fault", values: { "differential-pressure": { share: 0.5 }, fault: true }, needs: ["fault"] }
    ],
    read: readNumbers("differential-pressure"),
    draw: (view) => [
      el("path", { "data-part": "pipes", d: "M0 14 H18 M32 0 V6 M32 58 V64", fill: "none", ...LINE }),
      el("path", {
        "data-part": "body",
        d: "M18 6 H46 V26 L35 58 H29 L18 26 Z",
        fill: view.unknown ? HATCH : BODY,
        stroke: "none"
      }),
      el("path", { "data-part": "cylinder", d: "M18 26 V6 H46 V26", fill: "none", ...LINE, "stroke-linejoin": "round" }),
      el("path", {
        "data-part": "cone",
        d: "M18 26 L29 58 H35 L46 26 Z",
        fill: "none",
        ...LINE,
        "stroke-linejoin": "round"
      }),
      // The vortex finder: the gas outlet's tube reaching into the cylinder.
      el("path", { "data-part": "vortex-finder", d: "M28 6 V20 M36 6 V20", fill: "none", ...LINE, "stroke-width": 1.5 })
    ]
  };
  var CRUSHER = {
    ...MACHINE2,
    properties: [...MACHINE2.properties, "load"],
    read: readRunningWith("load", true),
    states: runningStates((running) => ({ load: running ? 72 : 0 })),
    draw: (view) => [
      el("path", { "data-part": "pipes", d: "M32 0 V12 M32 58 V64", fill: "none", ...LINE }),
      el("path", {
        "data-part": "housing",
        d: "M10 12 H54 V48 L44 58 H20 L10 48 Z",
        fill: view.unknown ? HATCH : BODY,
        ...LINE,
        "stroke-linejoin": "round"
      }),
      el("path", {
        "data-part": "breaker-plate",
        d: "M54 20 L48 24 L54 28 L48 32 L54 36 L48 40",
        fill: "none",
        ...LINE,
        "stroke-linejoin": "round"
      }),
      ...view.unknown ? [] : [
        rotor(30, 34, 15, view, [
          ...[0, 90, 180, 270].map(
            (angle) => el("rect", {
              x: 28,
              y: 20,
              width: 4,
              height: 9,
              rx: 1,
              fill: paint(view),
              transform: `rotate(${angle} 30 34)`
            })
          ),
          el("circle", { cx: 30, cy: 34, r: 6, fill: BODY, ...LINE })
        ])
      ]
    ]
  };
  var SCREEN = {
    ...MACHINE2,
    read: readRunning,
    states: runningStates(),
    draw: (view) => [
      el("path", { "data-part": "pipes", d: "M8 0 V21 M58 44 H64 M32 47 V64", fill: "none", ...LINE }),
      el("path", {
        "data-part": "deck",
        d: "M6 20 L58 40 V48 L6 28 Z",
        fill: view.unknown ? HATCH : BODY,
        ...LINE,
        "stroke-linejoin": "round"
      }),
      el("path", {
        "data-part": "mesh",
        d: "M9 25 L55 43",
        fill: "none",
        ...LINE,
        "stroke-width": 1.5,
        "stroke-dasharray": "3 3"
      }),
      el("path", {
        "data-part": "springs",
        d: "M14 31 L11 34 L17 37 L11 40 L14 42 M50 45 L47 48 L53 51 L47 54 L50 56",
        fill: "none",
        ...LINE,
        "stroke-width": 1.5,
        "stroke-linejoin": "round"
      }),
      el("path", { "data-part": "mount", d: "M32 22 V30", fill: "none", ...LINE }),
      el("circle", { "data-part": "exciter", cx: 32, cy: 14, r: 8, fill: BODY, ...LINE }),
      ...view.unknown ? [] : [rotor(32, 14, 6, view, [el("circle", { cx: 32, cy: 9.5, r: 2.5, fill: paint(view) })])]
    ]
  };

  // src/hmiBuilder/drawing/symbols/pump.ts
  var CENTRE = { x: 30, y: 36 };
  var VANES = 6;
  var PUMP = {
    properties: ["running", "fault", "manual", "out-of-service", "speed"],
    deciding: ["fault", "running"],
    sample: "running",
    // A variable-speed pump gives its speed while it runs.
    read: readRunningWith("speed", true),
    states: runningStates((running) => ({ speed: running ? 62 : 0 })),
    draw: (view) => [
      // A variable-speed pump: the ISO 14617 arrow of variability, passing behind the casing.
      ...view.variant === "variable-speed" ? [
        el("path", {
          "data-part": "variable",
          d: "M3 61 L59 5 M59 5 L51.3 7.1 M59 5 L56.9 12.7",
          fill: "none",
          ...LINE
        })
      ] : [],
      el("path", { "data-part": "inlet", d: `M0 ${CENTRE.y} H10`, fill: "none", ...LINE }),
      el("path", { "data-part": "stand", d: "M21 51 L16 62 H44 L39 51 Z", fill: BODY, ...LINE }),
      // The casing and its outlet in one outline: the outlet leaves the top of the casing along its
      // tangent and ends at the symbol's right edge.
      el("path", {
        "data-part": "casing",
        d: "M30 16 H64 V24 H46 A20 20 0 1 1 30 16 Z",
        fill: view.unknown ? HATCH : BODY,
        ...LINE
      }),
      ...view.unknown ? [] : [impeller(view)]
    ]
  };
  function impeller(view) {
    const paint2 = view.turning ? MOVING : STILL;
    const point = (radius, degrees) => {
      const angle = degrees * Math.PI / 180;
      return `${round2(CENTRE.x + radius * Math.cos(angle))} ${round2(CENTRE.y + radius * Math.sin(angle))}`;
    };
    const vanes = Array.from({ length: VANES }, (_, index) => {
      const root = 360 / VANES * index;
      return `M${point(5.5, root)} Q${point(11, root - 12)} ${point(14, root - 42)}`;
    }).join(" ");
    return el(
      "g",
      {
        "data-part": "impeller",
        class: view.turning ? "hmi-spin" : void 0,
        style: view.turning ? `animation-delay: -${view.turning.delayMs}ms` : void 0
      },
      [
        el("circle", { cx: CENTRE.x, cy: CENTRE.y, r: 15, fill: "none", stroke: "none" }),
        el("path", {
          d: vanes,
          fill: "none",
          stroke: paint2,
          "stroke-width": 2.5,
          "stroke-linecap": "round",
          "vector-effect": "non-scaling-stroke"
        }),
        el("circle", { cx: CENTRE.x, cy: CENTRE.y, r: 3.5, fill: paint2 })
      ]
    );
  }

  // src/hmiBuilder/drawing/symbols/supply.ts
  var SUPPLY = {
    properties: ["pressure"],
    deciding: ["pressure"],
    states: [
      { id: "normal", name: "Normal", values: { pressure: { share: 0.6 } }, needs: ["pressure"] },
      { id: "low", name: "Low", values: { pressure: { share: 0.1 } }, needs: ["pressure"] }
    ],
    sample: "normal",
    read: readNumbers("pressure"),
    draw: (view) => [
      el("path", {
        "data-part": "connector",
        d: "M4 22 H22 L32 32 L22 42 H4 Z",
        fill: view.unknown ? HATCH : BODY,
        ...LINE
      }),
      ...view.variant === "regulated" ? [
        el("g", { "data-part": "regulator" }, [
          el("path", { d: "M33 32 H38 M58 32 H64 M48 32 V20 M55 20 H61 V31", fill: "none", ...LINE }),
          el("path", { d: "M38 25 L48 32 L38 39 Z M58 25 L48 32 L58 39 Z", fill: BODY, ...LINE }),
          el("path", { d: "M41 20 A7 6 0 0 1 55 20 Z", fill: BODY, ...LINE })
        ])
      ] : [el("path", { "data-part": "line", d: "M33 32 H64", fill: "none", ...LINE })]
    ]
  };

  // src/hmiBuilder/drawing/symbols/tankCascade.ts
  var UPPER = { left: 6, right: 42, top: 8, bottom: 30 };
  var LOWER = { left: 54, right: 90, top: 40, bottom: 66 };
  function state4(id, name, upper, lower) {
    return {
      id,
      name,
      values: { "upper-level": { share: upper }, "lower-level": { share: lower } },
      needs: ["upper-level|lower-level"]
    };
  }
  var TANK_CASCADE = {
    properties: ["upper-level", "lower-level"],
    deciding: ["upper-level", "lower-level"],
    states: [
      state4("upper-full", "Upper full", 0.8, 0.3),
      state4("even", "Even", 0.5, 0.5),
      state4("lower-full", "Lower full", 0.2, 0.85)
    ],
    sample: "even",
    read: readNumbers("upper-level", "lower-level"),
    rules: [
      { part: "upper-liquid", level: "upper-level" },
      { part: "lower-liquid", level: "lower-level" }
    ],
    outline: `${vesselOutline(UPPER)} ${vesselOutline(LOWER)}`,
    draw: (view) => [
      ...openVessel(UPPER, "upper-liquid", view.parts?.["upper-liquid"]?.level, view.unknown),
      ...openVessel(LOWER, "lower-liquid", view.parts?.["lower-liquid"]?.level, view.unknown),
      el("path", { "data-part": "inlet", d: "M14 0 V12", fill: "none", ...LINE }),
      // The upper tank drains from its bottom into the lower one, which it enters from above.
      el("path", { "data-part": "drain", d: "M24 31 V35 H66 V46", fill: "none", ...LINE }),
      el("path", { "data-part": "outlet", d: "M91 60 H96", fill: "none", ...LINE })
    ]
  };

  // src/hmiBuilder/drawing/symbols/thermal.ts
  var HEATER_VESSEL = { x: 8, y: 6, width: 48, height: 52, rx: 6 };
  var JACKET = "M10 22 V50 Q10 60 20 60 H44 Q54 60 54 50 V22 Z";
  var JACKETED = { x: 16, y: 6, width: 32, height: 50, rx: 8 };
  var COUPLED = { x: 6, y: 6, width: 84, height: 52, rx: 6 };
  function fan(x, y, radius, spin) {
    const paint2 = spin ? MOVING : STILL;
    const point = (r, degrees) => {
      const angle = degrees * Math.PI / 180;
      return `${round2(x + r * Math.cos(angle))} ${round2(y + r * Math.sin(angle))}`;
    };
    const vanes = [0, 120, 240].map((root) => `M${point(3, root)} Q${point(radius * 0.7, root - 10)} ${point(radius * 0.85, root - 50)}`).join(" ");
    return el(
      "g",
      {
        "data-part": "fan",
        class: spin ? "hmi-spin" : void 0,
        style: spin ? `animation-delay: -${spin.delayMs}ms` : void 0
      },
      [
        el("circle", { cx: x, cy: y, r: radius, fill: "none", stroke: "none" }),
        el("path", {
          d: vanes,
          fill: "none",
          stroke: paint2,
          "stroke-width": 2.5,
          "stroke-linecap": "round",
          "vector-effect": "non-scaling-stroke"
        }),
        el("circle", { cx: x, cy: y, r: 2.5, fill: paint2 })
      ]
    );
  }
  function heat(xs, y) {
    const waves = xs.map((x) => `M${x} ${y} q3 -3 0 -6 q-3 -3 0 -6`).join(" ");
    return el("path", {
      "data-part": "heat",
      d: waves,
      fill: "none",
      stroke: MOVING,
      "stroke-width": 1.5,
      "stroke-linecap": "round",
      "vector-effect": "non-scaling-stroke"
    });
  }
  var readTemperature = (value, frame, faulted, object) => {
    const reading = readNumbers("temperature")(value, frame, faulted, object);
    return reading.word || faulted ? reading : { ...reading, word: percentWord(value("level")) ?? percentWord(value("power")) ?? "" };
  };
  var DOOR = { hinge: [76, 46], length: 20, opens: 75 };
  var COLD_ROOM = {
    properties: ["door-open", "temperature"],
    deciding: ["temperature", "door-open"],
    states: [
      {
        id: "closed",
        name: "Door shut",
        values: { "door-open": false, temperature: { share: 0.25 } },
        needs: ["door-open"]
      },
      { id: "open", name: "Door open", values: { "door-open": true, temperature: { share: 0.4 } }, needs: ["door-open"] }
    ],
    sample: "closed",
    read: (value, frame, faulted, object) => {
      const reading = readNumbers("temperature")(value, frame, faulted, object);
      const open = value("door-open");
      return {
        ...reading,
        state: open === void 0 ? reading.state : open.value === true ? "door-open" : "door-shut",
        view: { ...reading.view, opening: open?.value === true ? 1 : 0 }
      };
    },
    draw: (view) => {
      const [hx, hy] = DOOR.hinge;
      const angle = (view.opening ?? 0) * DOOR.opens * Math.PI / 180;
      const end = [round2(hx + DOOR.length * Math.sin(angle)), round2(hy - DOOR.length * Math.cos(angle))];
      const open = (view.opening ?? 0) > 0;
      return [
        el("path", { "data-part": "body", d: "M6 6 H78 V58 H6 Z", fill: view.unknown ? HATCH : BODY, stroke: "none" }),
        // Insulated walls, open where the door is.
        el("path", {
          "data-part": "walls",
          d: "M78 26 V6 H6 V58 H78 V46 M74 26 V10 H10 V54 H74 V46 M74 26 H78 M74 46 H78",
          fill: "none",
          ...LINE
        }),
        // The snowflake that marks a cold room.
        el("path", {
          "data-part": "cold",
          d: "M30 23 V41 M22.2 27.5 L37.8 36.5 M22.2 36.5 L37.8 27.5",
          fill: "none",
          ...LINE
        }),
        ...view.unknown ? [] : [
          ...open ? [
            el("path", {
              "data-part": "swing",
              d: `M${hx} ${hy - DOOR.length} A${DOOR.length} ${DOOR.length} 0 0 1 ${end[0]} ${end[1]}`,
              fill: "none",
              ...LINE,
              "stroke-dasharray": "3 3"
            })
          ] : [],
          el("path", {
            "data-part": "door",
            "data-open": String(open),
            d: `M${hx} ${hy} L${end[0]} ${end[1]}`,
            fill: "none",
            stroke: open ? MOVING : STILL,
            "stroke-width": 3,
            "stroke-linecap": "round",
            "vector-effect": "non-scaling-stroke"
          })
        ]
      ];
    }
  };
  var REFRIGERATION_UNIT = {
    properties: ["running", "fault", "manual", "out-of-service"],
    deciding: ["fault", "running"],
    states: runningStates(),
    sample: "running",
    read: readRunning,
    rules: [{ part: "fan", spin: "running" }],
    draw: (view) => [
      el("rect", {
        "data-part": "housing",
        x: 4,
        y: 8,
        width: 88,
        height: 48,
        rx: 4,
        fill: view.unknown ? HATCH : BODY,
        ...LINE
      }),
      // The compressor (ISO 10628-2): a circle with its two lines narrowing in the flow's direction.
      el("circle", { "data-part": "compressor", cx: 28, cy: 32, r: 15, fill: BODY, ...LINE }),
      el("path", { d: "M15.5 24 L40 28.5 M15.5 40 L40 35.5", fill: "none", ...LINE }),
      el("circle", { "data-part": "shroud", cx: 66, cy: 32, r: 15, fill: BODY, ...LINE }),
      ...view.unknown ? [] : [fan(66, 32, 13, view.parts?.fan?.spin)]
    ]
  };
  var HEATER = {
    properties: ["power", "temperature", "level"],
    deciding: ["power", "temperature"],
    states: [
      {
        id: "heating",
        name: "Heating",
        values: { power: 40, temperature: { share: 0.55 }, level: 80 },
        needs: ["power"]
      },
      { id: "idle", name: "Idle", values: { power: 0, temperature: { share: 0.3 }, level: 80 }, needs: ["power"] }
    ],
    sample: "heating",
    read: readTemperature,
    rules: [
      { part: "element", active: "power" },
      { part: "liquid", level: "level", range: [0, 100] }
    ],
    outline: roundedRectOutline(HEATER_VESSEL),
    draw: (view) => {
      const active = view.parts?.element?.active === true;
      return [
        el("rect", { "data-part": "body", ...HEATER_VESSEL, fill: view.unknown ? HATCH : BODY, stroke: "none" }),
        ...view.unknown ? [] : roundedLiquid("liquid", { x: 9, y: 7, width: 46, height: 50 }, view.parts?.liquid?.level, 5),
        el("rect", { "data-part": "vessel", ...HEATER_VESSEL, fill: "none", ...LINE }),
        el("path", { "data-part": "pipes", d: "M20 0 V6 M57 16 H64", fill: "none", ...LINE }),
        // The heating element: a coil across the bottom, its leads through the wall.
        el("path", {
          "data-part": "element",
          "data-active": String(active),
          d: "M8 48 H13 L17 42 L21 50 L25 42 L29 50 L33 42 L37 50 L41 42 L45 50 L49 42 L51 46",
          fill: "none",
          stroke: active ? MOVING : STILL,
          "stroke-width": 2.5,
          "stroke-linejoin": "round",
          "stroke-linecap": "round",
          "vector-effect": "non-scaling-stroke"
        }),
        ...active && !view.unknown ? [heat([22, 32, 42], 37)] : []
      ];
    }
  };
  var COOLER = {
    properties: ["running", "fault", "manual", "out-of-service"],
    deciding: ["fault", "running"],
    states: runningStates(),
    sample: "running",
    read: readRunning,
    rules: [{ part: "fan", spin: "running" }],
    draw: (view) => [
      el("path", { "data-part": "pipes", d: "M0 18 H6 M58 18 H64", fill: "none", ...LINE }),
      // The tube bundle the air cools, and its fan beneath (ISO 10628-2 air cooler).
      el("rect", {
        "data-part": "bundle",
        x: 6,
        y: 10,
        width: 52,
        height: 16,
        rx: 2,
        fill: view.unknown ? HATCH : BODY,
        ...LINE
      }),
      el("path", { d: "M11 15 H53 M11 21 H53", fill: "none", ...LINE }),
      el("circle", { "data-part": "shroud", cx: 32, cy: 45, r: 14, fill: BODY, ...LINE }),
      el("path", { d: "M32 31 V26", fill: "none", ...LINE }),
      ...view.unknown ? [] : [fan(32, 45, 12, view.parts?.fan?.spin)]
    ]
  };
  var JACKETED_VESSEL = {
    properties: ["level", "temperature"],
    deciding: ["level", "temperature"],
    states: [
      {
        id: "filled",
        name: "Filled",
        values: { level: 60, temperature: { share: 0.5 } },
        needs: ["level|temperature"]
      }
    ],
    sample: "filled",
    read: readTemperature,
    rules: [{ part: "liquid", level: "level", range: [0, 100] }],
    outline: `${JACKET} ${roundedRectOutline(JACKETED)}`,
    draw: (view) => [
      // The jacket around the lower part of the vessel, then the vessel over it.
      el("path", { "data-part": "jacket", d: JACKET, fill: BODY, ...LINE }),
      el("path", { "data-part": "pipes", d: "M32 0 V6 M32 61 V64 M0 52 H9 M55 26 H64", fill: "none", ...LINE }),
      el("rect", { "data-part": "body", ...JACKETED, fill: view.unknown ? HATCH : BODY, stroke: "none" }),
      ...view.unknown ? [] : roundedLiquid("liquid", { x: 17, y: 7, width: 30, height: 48 }, view.parts?.liquid?.level, 7),
      el("rect", { "data-part": "vessel", ...JACKETED, fill: "none", ...LINE })
    ]
  };
  var COUPLED_VESSELS = {
    properties: ["temperature-1", "temperature-2"],
    deciding: ["temperature-1", "temperature-2"],
    states: [
      {
        id: "left-warmer",
        name: "Left warmer",
        values: { "temperature-1": { share: 0.7 }, "temperature-2": { share: 0.4 } },
        needs: ["temperature-1|temperature-2"]
      },
      {
        id: "even",
        name: "Even",
        values: { "temperature-1": { share: 0.5 }, "temperature-2": { share: 0.5 } },
        needs: ["temperature-1|temperature-2"]
      }
    ],
    sample: "left-warmer",
    // The heat passes the wall from the warmer vessel to the colder, when they differ by at least a
    // hundredth of the object's range.
    read: (value, frame, faulted, object) => {
      const reading = readNumbers("temperature-1", "temperature-2")(value, frame, faulted, object);
      const [left, right] = [Number(value("temperature-1")?.value), Number(value("temperature-2")?.value)];
      const least = ((object.max ?? 100) - (object.min ?? 0)) / 100;
      if (!Number.isFinite(left) || !Number.isFinite(right) || Math.abs(left - right) < least) return reading;
      return { ...reading, view: { ...reading.view, direction: left > right ? "right" : "left" } };
    },
    outline: roundedRectOutline(COUPLED),
    draw: (view) => [
      el("path", { "data-part": "pipes", d: "M20 0 V6 M20 58 V64 M76 0 V6 M76 58 V64", fill: "none", ...LINE }),
      el("rect", { "data-part": "vessels", ...COUPLED, fill: view.unknown ? HATCH : BODY, ...LINE }),
      // The wall the heat passes through, drawn heavy.
      el("path", {
        "data-part": "wall",
        d: "M48 7 V57",
        fill: "none",
        stroke: LINE.stroke,
        "stroke-width": 4,
        "vector-effect": "non-scaling-stroke"
      }),
      ...view.direction && !view.unknown ? [heatFlow(view.direction)] : []
    ]
  };
  function heatFlow(direction) {
    const [from, to, back] = direction === "right" ? [40, 56, 52] : [56, 40, 44];
    const arrows = [20, 32, 44].map((y) => `M${from} ${y} H${to} M${back} ${y - 3} L${to} ${y} L${back} ${y + 3}`).join(" ");
    return el("path", {
      "data-part": "heat-flow",
      "data-direction": direction,
      d: arrows,
      fill: "none",
      stroke: MOVING,
      "stroke-width": 1.5,
      "stroke-linecap": "round",
      "stroke-linejoin": "round",
      "vector-effect": "non-scaling-stroke"
    });
  }
  var HEAT_DRAW_OFF = {
    properties: ["power"],
    deciding: ["power"],
    states: [
      { id: "drawing", name: "Drawing heat", values: { power: { share: 0.4 } }, needs: ["power"] },
      { id: "idle", name: "Idle", values: { power: 0 }, needs: ["power"] }
    ],
    sample: "drawing",
    read: (value, frame, faulted, object) => ({
      ...readNumbers("power")(value, frame, faulted, object),
      word: shownBoundNumber(value, "power", frame, object) ?? ""
    }),
    rules: [{ part: "heat", active: "power" }],
    draw: (view) => [
      // A finned radiator the heat leaves through, and the heat rising from it while it draws.
      el("path", { "data-part": "pipes", d: "M0 44 H12 M52 44 H64", fill: "none", ...LINE }),
      el("path", {
        "data-part": "fins",
        d: "M17 39 V31 M23 39 V31 M29 39 V31 M35 39 V31 M41 39 V31 M47 39 V31",
        fill: "none",
        ...LINE
      }),
      el("rect", {
        "data-part": "radiator",
        x: 12,
        y: 39,
        width: 40,
        height: 10,
        rx: 2,
        fill: view.unknown ? HATCH : BODY,
        ...LINE
      }),
      ...view.parts?.heat?.active && !view.unknown ? [heat([20, 32, 44], 26)] : []
    ]
  };

  // src/hmiBuilder/drawing/symbols/geometry.ts
  var SYMBOL_GEOMETRY = {
    agitator: { size: [64, 64], ports: {} },
    analyzer: { size: [48, 48], label: "beside", ports: {} },
    "axis-indicator": { size: [64, 64], ports: {} },
    blower: {
      size: [64, 64],
      ports: { inlet: { at: [0, 32], direction: "left" }, outlet: { at: [64, 32], direction: "right" } }
    },
    breaker: { size: [64, 64], ports: {} },
    "cold-room": { size: [96, 64], ports: {} },
    contactor: { size: [64, 64], ports: {} },
    "control-valve": {
      size: [64, 64],
      ports: { inlet: { at: [0, 44], direction: "left" }, outlet: { at: [64, 44], direction: "right" } }
    },
    controller: { size: [48, 48], label: "beside", ports: {} },
    conveyor: { size: [96, 40], ports: {} },
    cooler: {
      size: [64, 64],
      ports: { inlet: { at: [0, 18], direction: "left" }, outlet: { at: [64, 18], direction: "right" } }
    },
    "coupled-vessels": {
      size: [96, 64],
      ports: {
        "inlet-1": { at: [20, 0], direction: "up" },
        "outlet-1": { at: [20, 64], direction: "down" },
        "inlet-2": { at: [76, 0], direction: "up" },
        "outlet-2": { at: [76, 64], direction: "down" }
      }
    },
    coupling: { size: [96, 64], ports: {} },
    crusher: {
      size: [64, 64],
      ports: { inlet: { at: [32, 0], direction: "up" }, outlet: { at: [32, 64], direction: "down" } }
    },
    cyclone: {
      size: [64, 64],
      ports: {
        inlet: { at: [0, 14], direction: "left" },
        "gas-outlet": { at: [32, 0], direction: "up" },
        "solids-outlet": { at: [32, 64], direction: "down" }
      }
    },
    cylinder: { size: [96, 40], ports: {} },
    damper: {
      size: [64, 64],
      ports: { inlet: { at: [0, 32], direction: "left" }, outlet: { at: [64, 32], direction: "right" } }
    },
    device: { size: [64, 64], ports: {} },
    "digital-switch": { size: [48, 48], label: "beside", ports: {} },
    "dosing-pump": {
      size: [64, 64],
      ports: { inlet: { at: [14, 64], direction: "down" }, outlet: { at: [14, 0], direction: "up" } }
    },
    drive: { size: [64, 64], ports: {} },
    drum: { size: [64, 64], ports: {} },
    encoder: { size: [64, 64], ports: {} },
    fan: { size: [64, 64], ports: {} },
    filter: {
      size: [64, 64],
      ports: { inlet: { at: [0, 32], direction: "left" }, outlet: { at: [64, 32], direction: "right" } }
    },
    "flow-sensor": { size: [48, 48], label: "beside", ports: {} },
    "gravity-tank": {
      size: [64, 64],
      ports: { inlet: { at: [20, 0], direction: "up" }, outlet: { at: [32, 64], direction: "down" } }
    },
    "heat-draw-off": {
      size: [64, 64],
      ports: { inlet: { at: [0, 44], direction: "left" }, outlet: { at: [64, 44], direction: "right" } }
    },
    "heat-exchanger": {
      size: [64, 64],
      ports: {
        inlet: { at: [0, 32], direction: "left" },
        outlet: { at: [64, 32], direction: "right" },
        "medium-inlet": { at: [32, 0], direction: "up" },
        "medium-outlet": { at: [32, 64], direction: "down" }
      }
    },
    heater: {
      size: [64, 64],
      ports: { inlet: { at: [20, 0], direction: "up" }, outlet: { at: [64, 16], direction: "right" } }
    },
    "jacketed-vessel": {
      size: [64, 64],
      ports: {
        inlet: { at: [32, 0], direction: "up" },
        outlet: { at: [32, 64], direction: "down" },
        "jacket-inlet": { at: [0, 52], direction: "left" },
        "jacket-outlet": { at: [64, 26], direction: "right" }
      }
    },
    "level-sensor": { size: [48, 48], label: "beside", ports: {} },
    "level-switch": { size: [48, 48], label: "beside", ports: {} },
    mixer: {
      size: [64, 64],
      ports: {
        inlet: { at: [0, 32], direction: "left" },
        "inlet-2": { at: [24, 64], direction: "down" },
        outlet: { at: [64, 32], direction: "right" }
      }
    },
    motor: { size: [64, 64], ports: {} },
    "motor-valve": {
      size: [64, 64],
      ports: { inlet: { at: [0, 44], direction: "left" }, outlet: { at: [64, 44], direction: "right" } }
    },
    "network-link": { size: [64, 64], ports: {} },
    "position-sensor": { size: [48, 48], label: "beside", ports: {} },
    "pressure-sensor": { size: [48, 48], label: "beside", ports: {} },
    "pressure-switch": { size: [48, 48], label: "beside", ports: {} },
    pump: {
      size: [64, 64],
      ports: { inlet: { at: [0, 36], direction: "left" }, outlet: { at: [64, 20], direction: "right" } }
    },
    "refrigeration-unit": { size: [96, 64], ports: {} },
    "rotary-arm": { size: [64, 64], ports: {} },
    screen: {
      size: [64, 64],
      ports: {
        inlet: { at: [8, 0], direction: "up" },
        oversize: { at: [64, 44], direction: "right" },
        undersize: { at: [32, 64], direction: "down" }
      }
    },
    "sensor-pair": { size: [112, 48], label: "beside", ports: {} },
    "servo-motor": { size: [96, 64], ports: {} },
    shaft: { size: [64, 64], ports: {} },
    "speed-sensor": { size: [48, 48], label: "beside", ports: {} },
    supply: { size: [64, 64], ports: { outlet: { at: [64, 32], direction: "right" } } },
    tank: {
      size: [64, 64],
      ports: { inlet: { at: [20, 0], direction: "up" }, outlet: { at: [64, 46], direction: "right" } }
    },
    "tank-cascade": {
      size: [96, 72],
      ports: { inlet: { at: [14, 0], direction: "up" }, outlet: { at: [96, 60], direction: "right" } }
    },
    "temperature-sensor": { size: [48, 48], label: "beside", ports: {} },
    valve: {
      size: [64, 64],
      ports: { inlet: { at: [0, 44], direction: "left" }, outlet: { at: [64, 44], direction: "right" } }
    },
    vessel: {
      size: [64, 64],
      ports: { inlet: { at: [32, 0], direction: "up" }, outlet: { at: [32, 64], direction: "down" } }
    },
    vfd: { size: [64, 64], ports: {} },
    "weigh-scale": { size: [64, 64], ports: {} }
  };

  // src/hmiBuilder/drawing/symbols/index.ts
  var REGISTERED = /* @__PURE__ */ new Map();
  function symbolFor(type) {
    return SYMBOLS[type] ?? REGISTERED.get(type);
  }
  var ART = {
    pump: PUMP,
    valve: VALVE,
    "control-valve": CONTROL_VALVE,
    tank: TANK,
    "gravity-tank": GRAVITY_TANK,
    "tank-cascade": TANK_CASCADE,
    "dosing-pump": DOSING_PUMP,
    supply: SUPPLY,
    mixer: MIXER,
    "temperature-sensor": instrument("TT"),
    "level-sensor": instrument("LT"),
    "flow-sensor": instrument("FT"),
    "pressure-sensor": instrument("PT"),
    "position-sensor": instrument("ZT"),
    "speed-sensor": instrument("ST"),
    "sensor-pair": SENSOR_PAIR,
    controller: CONTROLLER,
    "cold-room": COLD_ROOM,
    "refrigeration-unit": REFRIGERATION_UNIT,
    heater: HEATER,
    cooler: COOLER,
    "jacketed-vessel": JACKETED_VESSEL,
    "coupled-vessels": COUPLED_VESSELS,
    "heat-draw-off": HEAT_DRAW_OFF,
    motor: MOTOR,
    device: DEVICE,
    "servo-motor": SERVO_MOTOR,
    shaft: SHAFT,
    drum: DRUM,
    coupling: COUPLING,
    encoder: ENCODER,
    "rotary-arm": ROTARY_ARM,
    "axis-indicator": AXIS_INDICATOR,
    "network-link": NETWORK_LINK,
    fan: FAN,
    blower: BLOWER,
    agitator: AGITATOR,
    conveyor: CONVEYOR,
    damper: DAMPER,
    cylinder: CYLINDER,
    "motor-valve": MOTOR_VALVE,
    "weigh-scale": WEIGH_SCALE,
    analyzer: ANALYZER,
    "level-switch": LEVEL_SWITCH,
    "digital-switch": DIGITAL_SWITCH,
    "pressure-switch": PRESSURE_SWITCH,
    vessel: VESSEL,
    "heat-exchanger": HEAT_EXCHANGER,
    filter: FILTER,
    cyclone: CYCLONE,
    crusher: CRUSHER,
    screen: SCREEN,
    vfd: VFD,
    drive: DRIVE,
    contactor: CONTACTOR,
    breaker: BREAKER
  };
  function shipped(type, art) {
    const geometry = SYMBOL_GEOMETRY[type];
    if (!geometry) throw new Error(`The symbol ${type} has no geometry in the runtime's table.`);
    return { ...art, ...geometry };
  }
  var SYMBOLS = Object.fromEntries(
    Object.entries(ART).map(([type, art]) => [type, shipped(type, art)])
  );

  // src/hmiBuilder/drawing/adaptiveShared.ts
  var PLACED_FACEPLATE = "faceplate";
  var PLACED_HEADER = 44;
  var SPACE = 16;
  var TITLE = 44;
  var CONTAINERS = /* @__PURE__ */ new Set(["panel", "group"]);
  var CONTROLS = /* @__PURE__ */ new Set([
    "button",
    "pulse-button",
    "switch",
    "selector",
    "mode-selector",
    "slider",
    "numeric-input",
    "setpoint",
    "page-button"
  ]);
  function isGraphic(type) {
    return symbolFor(type) !== void 0 || type === "junction" || type === "line" || type === "image";
  }
  function readingOrder(blocks) {
    const bands = [];
    let bandBottom = -Infinity;
    for (const block of [...blocks].sort((a, b) => a.box.y - b.box.y || a.box.x - b.box.x)) {
      const bottom = block.box.y + block.box.height;
      if (bands.length > 0 && block.box.y < bandBottom) {
        bands[bands.length - 1].push(block);
        bandBottom = Math.max(bandBottom, bottom);
      } else {
        bands.push([block]);
        bandBottom = bottom;
      }
    }
    return bands.flatMap((band) => {
      const columns = [];
      for (const block of [...band].sort((a, b) => a.box.x - b.box.x || a.box.y - b.box.y)) {
        const last = columns[columns.length - 1];
        if (last && block.box.x < last.right) {
          last.blocks.push(block);
          last.right = Math.max(last.right, block.box.x + block.box.width);
        } else {
          columns.push({ right: block.box.x + block.box.width, blocks: [block] });
        }
      }
      return columns.flatMap((column) => column.blocks.sort((a, b) => a.box.y - b.box.y || a.box.x - b.box.x));
    });
  }
  function blocksOf(page) {
    const containers = page.object.filter((object) => CONTAINERS.has(object.type));
    const holder = /* @__PURE__ */ new Map();
    for (const object of page.object) {
      const holders = containers.filter((container) => container.id !== object.id && holds(container, object));
      holders.sort((a, b) => a.size[0] * a.size[1] - b.size[0] * b.size[1]);
      if (holders[0]) holder.set(object.id, holders[0].id);
    }
    const itemOf = (object) => ({
      object,
      inside: page.object.filter((other) => holder.get(other.id) === object.id).map(itemOf)
    });
    const loose = page.object.filter((object) => !holder.has(object.id));
    const blocks = loose.filter((object) => CONTAINERS.has(object.type)).map((object) => ({ container: itemOf(object), items: [], box: boxOf(object) }));
    const graphic = loose.filter((object) => !CONTAINERS.has(object.type) && isGraphic(object.type));
    for (const object of loose.filter((candidate) => !CONTAINERS.has(candidate.type) && !isGraphic(candidate.type))) {
      blocks.push({ items: [itemOf(object)], box: boxOf(object) });
    }
    if (graphic.length > 0) {
      const points = [
        ...graphic.flatMap((object) => [object.at, add(object.at, object.size)]),
        ...page.pipe.flatMap((pipe) => pipe.waypoints ?? [])
      ];
      const [left, upper] = [Math.min(...points.map((point) => point[0])), Math.min(...points.map((point) => point[1]))];
      const box = {
        x: left,
        y: upper,
        width: Math.max(...points.map((point) => point[0])) - left,
        height: Math.max(...points.map((point) => point[1])) - upper
      };
      blocks.push({ items: graphic.map(itemOf), box, graphic: true });
    }
    return blocks;
  }
  function scaled(objects, box, k) {
    const point = (point2) => [
      Math.round((point2[0] - box.x) * k),
      Math.round((point2[1] - box.y) * k)
    ];
    const laid = new Map(
      objects.map((object) => [
        object.id,
        {
          at: point(object.at),
          size: [Math.round(object.size[0] * k), Math.round(object.size[1] * k)]
        }
      ])
    );
    return { width: Math.round(box.width * k), height: Math.round(box.height * k), objects: laid, point };
  }
  function scaleFor(objects, wanted) {
    const least = Math.max(
      0,
      ...objects.filter((object) => CONTROLS.has(object.type)).map((object) => Math.min(1, Math.max(TOUCH / object.size[0], TOUCH / object.size[1])))
    );
    return Math.min(1, Math.max(wanted, least));
  }
  function shrunkPiece(item, room) {
    const box = boxOf(item.object);
    const all = flatten(item);
    return scaled(all, box, box.width > room ? scaleFor(all, room / box.width) : 1);
  }
  function arranged(container, width, piece = shrunkPiece) {
    const object = container.object;
    const gap = object.gap ?? SPACE;
    const upper = object.label ? TITLE : SPACE;
    const room = width - 2 * SPACE;
    const items = [...container.inside].sort(
      (a, b) => a.object.at[1] - b.object.at[1] || a.object.at[0] - b.object.at[0]
    );
    const pieces = items.map((item) => piece(item, room));
    const corners = [];
    let height = 0;
    if (object.arrange === "grid") {
      const cell = [
        Math.max(0, ...pieces.map((piece2) => piece2.width)),
        Math.max(0, ...pieces.map((piece2) => piece2.height))
      ];
      const columns = Math.max(1, Math.floor((room + gap) / (cell[0] + gap)));
      pieces.forEach(
        (_piece, index) => corners.push([index % columns * (cell[0] + gap), Math.floor(index / columns) * (cell[1] + gap)])
      );
      height = pieces.length > 0 ? Math.ceil(pieces.length / columns) * (cell[1] + gap) - gap : 0;
    } else if (object.arrange === "column") {
      for (const piece2 of pieces) {
        corners.push([0, height]);
        height += piece2.height + gap;
      }
      height = Math.max(0, height - gap);
    } else {
      let [x, y, line] = [0, 0, 0];
      for (const piece2 of pieces) {
        if (x > 0 && x + piece2.width > room) [x, y, line] = [0, y + line + gap, 0];
        corners.push([x, y]);
        x += piece2.width + gap;
        line = Math.max(line, piece2.height);
      }
      height = y + line;
    }
    const objects = /* @__PURE__ */ new Map();
    const total = upper + height + SPACE;
    objects.set(object.id, { at: [0, 0], size: [width, total] });
    pieces.forEach((piece2, index) => {
      for (const [id, where] of piece2.objects)
        objects.set(id, { ...where, at: add(where.at, [SPACE + corners[index][0], upper + corners[index][1]]) });
    });
    const origin = boxOf(object);
    return { width, height: total, objects, point: (point) => [point[0] - origin.x, point[1] - origin.y] };
  }
  function flatten(item) {
    return [item.object, ...item.inside.flatMap(flatten)];
  }
  function boxOf(object) {
    return { x: object.at[0], y: object.at[1], width: object.size[0], height: object.size[1] };
  }
  function holds(container, object) {
    const [outer, inner] = [boxOf(container), boxOf(object)];
    return inner.x >= outer.x && inner.y >= outer.y && inner.x + inner.width <= outer.x + outer.width && inner.y + inner.height <= outer.y + outer.height && inner.width * inner.height < outer.width * outer.height;
  }
  function overlap(a, b) {
    return a.x < b.x + b.width && b.x < a.x + a.width && a.y < b.y + b.height && b.y < a.y + a.height;
  }
  function add(a, b) {
    return [a[0] + b[0], a[1] + b[1]];
  }

  // src/hmiBuilder/drawing/textStyle.ts
  var TEXT_VARIANTS = {
    heading: { size: 26, weight: 650, colour: "text", line: 34 },
    body: { size: 18, weight: 500, colour: "text", line: 24 },
    caption: { size: 14, weight: 500, colour: "muted", line: 20 }
  };
  function textVariant(variant) {
    return TEXT_VARIANTS[variant ?? "body"] ?? TEXT_VARIANTS.body;
  }

  // src/hmiBuilder/drawing/touch.ts
  function opens(object) {
    const own = object.click ? Object.entries(object.click).find(([key]) => key !== "instance") : void 0;
    return own ?? (object.type !== "faceplate" && object.faceplate ? ["faceplate", object.faceplate] : void 0);
  }
  function isTouchTarget(object) {
    return CONTROLS.has(object.type) || opens(object) !== void 0;
  }
  function drawnBox(object) {
    const [x, y] = object.at;
    const [width, height] = object.size;
    if (object.rotation % 180 === 0) return { x, y, width, height };
    return { x: x + width / 2 - height / 2, y: y + height / 2 - width / 2, width: height, height: width };
  }
  function touchSize(object) {
    return [Math.max(TOUCH, object.size[0]), Math.max(TOUCH, object.size[1])];
  }
  function touchArea(object) {
    const [width, height] = touchSize(object);
    const box = drawnBox(object);
    const [across, down] = object.rotation % 180 === 0 ? [width, height] : [height, width];
    return [box.x + box.width / 2 - across / 2, box.y + box.height / 2 - down / 2, across, down];
  }
  function pressedObject(objects, x, y) {
    let found;
    let nearest = Infinity;
    for (const object of objects) {
      if (!object.touch) continue;
      const [left, top, width, height] = object.touch;
      if (x < left || x > left + width || y < top || y > top + height) continue;
      const box = drawnBox(object);
      const distance = Math.hypot(
        Math.max(box.x - x, 0, x - (box.x + box.width)),
        Math.max(box.y - y, 0, y - (box.y + box.height))
      );
      if (distance <= nearest) {
        found = object.id;
        nearest = distance;
      }
    }
    return found;
  }

  // src/hmiBuilder/drawing/adaptivePhone.ts
  var MARGIN = 16;
  var WIDE = /* @__PURE__ */ new Set(["table", "trend", "event-log", "alarm-list", "text", PLACED_FACEPLATE]);
  function adaptPhone(page, area, options = {}) {
    const width = area[0];
    const inner = width - 2 * MARGIN;
    const models = options.placed ?? {};
    const blocks = joined(page, blocksOf(page));
    if (blocks.length === 0) return { page, size: [width, area[1]], fit: false };
    const placed = [];
    const objects = /* @__PURE__ */ new Map();
    const processes = [];
    for (const block of readingOrder(blocks)) {
      const laid = layOutBlock(block, inner, models);
      const x = block.box.x + laid.width > width - MARGIN ? width - MARGIN - laid.width : block.box.x;
      const box = { x: Math.max(MARGIN, x), y: MARGIN, width: laid.width, height: laid.height };
      if (placed.some((other) => overlap(box, other))) box.x = MARGIN;
      for (let blocking = placed.filter((other) => overlap(box, other)); blocking.length > 0; blocking = placed.filter((other) => overlap(box, other))) {
        box.y = Math.max(...blocking.map((other) => other.y + other.height)) + SPACE;
      }
      placed.push(box);
      for (const [id, where] of laid.objects) objects.set(id, { ...where, at: add(where.at, [box.x, box.y]) });
      if (block.graphic)
        processes.push({
          ids: new Set(
            itemsOf(block).flatMap(flatten).map((object) => object.id)
          ),
          point: laid.point,
          corner: [box.x, box.y]
        });
    }
    const bottom = Math.max(...placed.map((box) => box.y + box.height));
    return {
      page: {
        ...page,
        object: page.object.map((object) => adaptedObject(object, objects.get(object.id))),
        pipe: page.pipe.map((pipe) => {
          const frame = processes.find((process) => process.ids.has(endOf(pipe.from)));
          return frame && pipe.waypoints ? { ...pipe, waypoints: pipe.waypoints.map((point) => add(frame.point(point), frame.corner)) } : pipe;
        })
      },
      size: [width, Math.max(area[1], bottom + MARGIN)],
      fit: false
    };
  }
  function placedContent(model, width) {
    const design = model.size ?? [width, 0];
    return design[0] <= width ? { page: model, size: design, fit: false } : adaptPhone(model, [width, 0]);
  }
  function adaptedObject(object, where) {
    if (!where) return object;
    const moved = { ...object, at: where.at, size: where.size };
    if (where.caption) moved.caption = where.caption;
    return isTouchTarget(moved) ? { ...moved, touch: touchArea(moved) } : moved;
  }
  function itemsOf(block) {
    return block.container ? [block.container] : block.items;
  }
  function endOf(port) {
    return port.split(".")[0];
  }
  function joined(page, blocks) {
    const owner = /* @__PURE__ */ new Map();
    blocks.forEach(
      (block, index) => itemsOf(block).flatMap(flatten).forEach((object) => owner.set(object.id, index))
    );
    const links = page.pipe.map((pipe) => [endOf(pipe.from), endOf(pipe.to)]);
    for (const object of page.object) {
      for (const target of [object.attach, object.measures, object.acts_on]) {
        if (!target) continue;
        if (!target.startsWith("pipe:")) links.push([object.id, target]);
        else if (page.pipe[Number(target.slice(5))])
          links.push([object.id, endOf(page.pipe[Number(target.slice(5))].from)]);
      }
    }
    const linked = new Set(links.flat());
    const process = /* @__PURE__ */ new Set();
    blocks.forEach((block, index) => {
      if (block.graphic || block.container && flatten(block.container).some((object) => linked.has(object.id)))
        process.add(index);
    });
    const parent = blocks.map((_block, index) => index);
    const find = (index) => parent[index] === index ? index : parent[index] = find(parent[index]);
    for (const [first, second] of links) {
      const [a, b] = [owner.get(first), owner.get(second)];
      if (a !== void 0 && b !== void 0 && process.has(a) && process.has(b)) parent[find(a)] = find(b);
    }
    const wholes = /* @__PURE__ */ new Map();
    const result = [];
    blocks.forEach((block, index) => {
      if (!process.has(index)) {
        result.push(block);
        return;
      }
      const root = find(index);
      const whole = wholes.get(root);
      if (whole) whole.items.push(...itemsOf(block));
      else {
        const made = { items: [...itemsOf(block)], box: block.box, graphic: true };
        wholes.set(root, made);
        result.push(made);
      }
    });
    for (const whole of wholes.values()) {
      const ids = new Set(whole.items.flatMap(flatten).map((object) => object.id));
      const corners = whole.items.flatMap((item) => [boxOf(item.object)]).flatMap(cornersOf);
      const bends = page.pipe.filter((pipe) => ids.has(endOf(pipe.from))).flatMap((pipe) => pipe.waypoints ?? []);
      const points = [...corners, ...bends];
      const [left, upper] = [Math.min(...points.map((point) => point[0])), Math.min(...points.map((point) => point[1]))];
      whole.box = {
        x: left,
        y: upper,
        width: Math.max(...points.map((point) => point[0])) - left,
        height: Math.max(...points.map((point) => point[1])) - upper
      };
    }
    return result;
  }
  function cornersOf(box) {
    return [
      [box.x, box.y],
      [box.x + box.width, box.y + box.height]
    ];
  }
  function layOutBlock(block, inner, models) {
    if (block.graphic) {
      const all = block.items.flatMap(flatten);
      return scaled(all, block.box, block.box.width > inner ? inner / block.box.width : 1);
    }
    if (block.container) return arranged(block.container, inner, (item, room) => pieceOf(item, room, models));
    const object = block.items[0].object;
    return leaf(object, inner, WIDE.has(object.type), models);
  }
  function pieceOf(item, room, models) {
    const object = item.object;
    if (CONTAINERS.has(object.type))
      return arranged(item, Math.min(object.size[0], room), (inside, space) => pieceOf(inside, space, models));
    return leaf(object, room, false, models);
  }
  function leaf(object, room, takes, models) {
    const [designWidth, designHeight] = object.size;
    let width;
    let height = designHeight;
    let caption;
    if (CONTROLS.has(object.type)) {
      width = Math.max(TOUCH, Math.min(designWidth, room));
      const sized = controlSize(object, width);
      height = sized.height;
      caption = sized.caption;
    } else if (WIDE.has(object.type)) {
      width = takes ? room : Math.min(designWidth, room);
      if (object.type === "text") height = textHeight(object, width);
      else if (object.type === PLACED_FACEPLATE) {
        const model = models[object.id];
        if (model) height = PLACED_HEADER + placedContent(model, width).size[1];
      }
    } else {
      const k = designWidth > room ? room / designWidth : 1;
      width = Math.round(designWidth * k);
      height = Math.round(designHeight * k);
    }
    const where = { at: [0, 0], size: [width, height], ...caption ? { caption } : {} };
    return {
      width,
      height,
      objects: /* @__PURE__ */ new Map([[object.id, where]]),
      point: (point) => [point[0] - object.at[0], point[1] - object.at[1]]
    };
  }
  function textHeight(object, width) {
    if (object.bind.text) return object.size[1];
    const style = textVariant(object.variant);
    const lines = wrapLines(translate(object.text ?? ""), width, style.size, style.weight);
    return Math.max(object.size[1], lines.length * style.line);
  }

  // src/hmiBuilder/display/placedFaceplates.ts
  var PlacedFaceplates = class {
    constructor(placed, operation, redraw, liveAt, page, phone = () => false) {
      this.page = page;
      this.phone = phone;
      this.placements = /* @__PURE__ */ new Map();
      /** The placements whose faceplate the project lacks. */
      this.lacking = [];
      for (const [id, data] of Object.entries(placed)) {
        if (data) {
          const placement = { data, shown: data.model };
          placement.commands = operation.popupSurface(
            {
              name: data.name,
              get model() {
                return placement.shown;
              },
              roles: data.roles
            },
            redraw,
            liveAt
          );
          this.placements.set(id, placement);
        } else this.lacking.push(id);
      }
    }
    /** The faceplates' models by placement, for the layout of a phone display: `null` where the
     * project lacks the faceplate. */
    models() {
      const models = Object.fromEntries(this.lacking.map((id) => [id, null]));
      for (const [id, { data }] of this.placements) models[id] = data.model;
      return models;
    }
    /** What the drawing needs of each placement. */
    frame() {
      const frame = Object.fromEntries(this.lacking.map((id) => [id, null]));
      for (const [id, placement] of this.placements) {
        const { data, commands } = placement;
        const object = this.page().object.find((candidate) => candidate.id === id);
        placement.shown = this.phone() && object ? placedContent(data.model, object.size[0]).page : data.model;
        frame[id] = {
          model: data.model,
          commands: commands.states(),
          drafts: commands.drafts(),
          locked: commands.locked()
        };
      }
      return frame;
    }
    /** A click inside a placement, on one of its objects; whether it was inside one. */
    click(target, option) {
      const found = this.within(target);
      if (!found) return false;
      if (found.object) found.placement.commands.click(found.object, option);
      return true;
    }
    /** A press inside a placement, at a point on the page; whether one of its controls took it. */
    press(target, at) {
      const found = this.within(target);
      if (!found?.object) return false;
      const taken = found.placement.commands.press(found.object, this.inner(found.id, at));
      this.dragging = taken ? found.id : void 0;
      return taken;
    }
    drag(at) {
      if (this.dragging) this.placements.get(this.dragging)?.commands.drag(this.inner(this.dragging, at));
    }
    release(at) {
      const id = this.dragging;
      this.dragging = void 0;
      if (id) this.placements.get(id)?.commands.release(this.inner(id, at));
    }
    /** The placement a target lies in, and the object of its faceplate the target belongs to. */
    within(target) {
      const box = target?.closest?.("[data-placed]");
      const id = box?.getAttribute("data-placed");
      const placement = id ? this.placements.get(id) : void 0;
      if (!box || !id || !placement) return void 0;
      const object = target?.closest?.("[data-object]");
      return {
        id,
        placement,
        object: object && box.contains(object) ? object.getAttribute("data-object") ?? void 0 : void 0
      };
    }
    /** A point on the page in a placement's own coordinates: the card keeps the faceplate's
     * proportions, centred in its object, with the header above the faceplate's objects. */
    inner(id, at) {
      const object = this.page().object.find((candidate) => candidate.id === id);
      const model = this.placements.get(id)?.data.model;
      if (!object || !model) return at;
      if (this.phone()) return { x: at.x - object.at[0], y: at.y - object.at[1] - PLACED_HEADER };
      const [width, height] = object.size;
      const [faceplateWidth, faceplateHeight] = model.size;
      const total = faceplateHeight + PLACED_HEADER;
      const scale = Math.min(width / faceplateWidth, height / total);
      const left = object.at[0] + (width - faceplateWidth * scale) / 2;
      const top = object.at[1] + (height - total * scale) / 2;
      return { x: (at.x - left) / scale, y: (at.y - top) / scale - PLACED_HEADER };
    }
  };

  // src/hmiBuilder/display/shared.ts
  var DEFAULT_SPAN_S = 300;
  function socketUrl(location, query) {
    const scheme = location.protocol === "https:" ? "wss:" : "ws:";
    return `${scheme}//${location.host}/ws/hmi?${query}`;
  }
  function parseMessage(data) {
    if (typeof data !== "string") return void 0;
    try {
      const message = JSON.parse(data);
      return typeof message === "object" && message !== null ? message : void 0;
    } catch {
      return void 0;
    }
  }
  function designPoint(surface, size, event) {
    const svg = surface.querySelector("svg") ?? surface;
    const box = svg.getBoundingClientRect();
    const scale = Math.min(box.width / size[0], box.height / size[1]) || 1;
    const left = box.left + (box.width - size[0] * scale) / 2;
    const top = box.top + (box.height - size[1] * scale) / 2;
    return { x: (event.clientX - left) / scale, y: (event.clientY - top) / scale };
  }
  function trendSpans(page, placed = []) {
    const spans = {};
    const objects = [page, ...placed].flatMap((model) => model.object);
    for (const object of objects.filter((candidate) => candidate.type === "trend")) {
      const spanMs = (object.span ?? DEFAULT_SPAN_S) * 1e3;
      for (const [name, binding] of Object.entries(object.bind)) {
        if (!NOT_PENS.includes(name)) spans[binding.path] = Math.max(spans[binding.path] ?? 0, spanMs);
      }
    }
    return spans;
  }

  // src/hmiBuilder/display/popups.ts
  var FACEPLATE = "faceplate:";
  var RECONNECT_MS = 2e3;
  var POPUP_MARGIN = 16;
  var POPUP_CSS = `
.hmi-popup-backdrop { position: fixed; inset: 0; z-index: 15; display: grid; place-items: center; background: rgba(0, 0, 0, 0.5); backdrop-filter: blur(2px); }
.hmi-popup { box-sizing: border-box; display: flex; flex-direction: column; width: min(var(--hmi-popup-width, 100%), 92vw); max-width: 92vw; border-radius: 16px; overflow: hidden; background: var(--hmi-surface); border: 1px solid var(--hmi-border); box-shadow: 0 24px 60px rgba(0, 0, 0, 0.5); max-height: calc(100vh - ${POPUP_MARGIN}px); max-height: calc(100dvh - ${POPUP_MARGIN}px); }
.hmi-popup-header { flex: none; display: flex; align-items: center; gap: 8px; padding: 10px 10px 10px 18px; border-bottom: 1px solid var(--hmi-border); }
.hmi-popup-heading { flex: 1; min-width: 0; }
.hmi-popup-header h2 { margin: 0; font: 650 16px var(--hmi-font); color: var(--hmi-text); }
.hmi-popup-header p { margin: 2px 0 0; font: 500 14px var(--hmi-font); color: var(--hmi-muted); }
.hmi-popup-header button { min-width: 36px; height: 36px; border-radius: 10px; cursor: pointer; border: 1px solid var(--hmi-border); background: var(--hmi-raised); color: var(--hmi-text); font: 600 14px var(--hmi-font); }
.hmi-popup-surface { aspect-ratio: var(--hmi-popup-ratio, auto); }
.hmi-popup-surface > svg { display: block; width: 100%; height: 100%; }
.hmi-popup-surface.hmi-scroll { aspect-ratio: auto; flex: 0 1 auto; min-height: 0; overflow: auto; }
.hmi-popup-surface.hmi-scroll > svg { width: auto; height: auto; }
.hmi-pinned { position: fixed; right: 24px; bottom: 24px; z-index: 12; display: flex; flex-direction: column-reverse; gap: 12px; }
@media ${PHONE_QUERY} {
  .hmi-popup { width: min(var(--hmi-popup-width, 100%), calc(100vw - ${POPUP_MARGIN}px)); max-width: none; }
  .hmi-popup-header button { min-width: 44px; height: 44px; }
  .hmi-pinned { right: 8px; bottom: 8px; max-width: calc(100vw - ${POPUP_MARGIN}px); }
  .hmi-popup-surface.hmi-scroll { scrollbar-gutter: stable; }
}
`;
  var Popups = class {
    constructor(root, host2, drawing, operation, follow) {
      this.root = root;
      this.host = host2;
      this.drawing = drawing;
      this.operation = operation;
      this.follow = follow;
      this.windows = [];
      this.disposed = false;
      this.keydown = (event) => {
        if (event.key === "Escape") this.windows[this.windows.length - 1]?.close();
      };
      root.ownerDocument.addEventListener("keydown", this.keydown);
    }
    /** Ends every popup with its owning display, including pending opens. */
    dispose() {
      this.disposed = true;
      this.root.ownerDocument.removeEventListener("keydown", this.keydown);
      [...this.windows].forEach((window2) => window2.close());
      this.pinnedArea?.remove();
    }
    /** Opens a popup by name, unless it is open already. */
    async open(name) {
      await this.show(name, `/api/hmi/popup?name=${encodeURIComponent(name)}`, name);
    }
    /** Opens the faceplate of an object, named `<page>/<object id>` (or `popup:<name>/<object id>`),
     * unless it is open already; `name` is the faceplate's, for a notice (§8.7, item 5). */
    async openFaceplate(source, name) {
      await this.show(`${FACEPLATE}${source}`, `/api/hmi/popup?faceplate=${encodeURIComponent(source)}`, name);
    }
    async show(address, url, name) {
      if (this.disposed || this.windows.some((window3) => window3.name === address)) return;
      let answer;
      try {
        answer = await this.host.fetchJson(url);
      } catch {
        if (this.disposed) return;
        this.operation.overlay.notice(
          say('The popup "{name}" cannot be opened: the runtime cannot be reached.', { name })
        );
        return;
      }
      if (this.disposed) return;
      const body = answer.body;
      const popup = body?.popup;
      if (answer.status !== 200 || !popup) {
        this.operation.overlay.notice(say('The popup "{name}" cannot be opened.', { name }));
        return;
      }
      this.drawing.registerSymbols(body?.symbols ?? []);
      const window2 = new PopupWindow(this, popup.name, popup.model, popup.roles ?? {}, body?.formats);
      this.windows.push(window2);
    }
    /** Every popup draws again, for stale ages and the session. */
    redraw() {
      this.windows.forEach((window2) => window2.redraw());
    }
    /** The area pinned popups stay in. */
    pinned() {
      if (!this.pinnedArea) {
        this.pinnedArea = this.root.ownerDocument.createElement("div");
        this.pinnedArea.className = "hmi-pinned";
        this.root.append(this.pinnedArea);
      }
      return this.pinnedArea;
    }
    forget(window2) {
      this.windows.splice(this.windows.indexOf(window2), 1);
    }
    get context() {
      return { root: this.root, host: this.host, drawing: this.drawing, operation: this.operation, follow: this.follow };
    }
  };
  var PopupWindow = class {
    constructor(popups, name, model, roles, formats) {
      this.popups = popups;
      this.name = name;
      this.model = model;
      this.formats = formats;
      /** The alarm list and records the popup's stream sends (specification 40, §5.1). */
      this.alarms = new AlarmView();
      this.pending = false;
      this.closed = false;
      this.dragging = false;
      this.cleanup = [];
      const { root, host: host2, operation, drawing } = popups.context;
      this.valuePaint = new ValuePaintQueue(
        (callback) => host2.schedule(callback),
        (element2, before, after) => updateNode(element2, before, after, drawing.renderToString)
      );
      const document2 = root.ownerDocument;
      this.backdrop = document2.createElement("div");
      this.backdrop.className = "hmi-popup-backdrop";
      this.backdrop.setAttribute("data-part", "popup-backdrop");
      this.window = document2.createElement("section");
      this.window.className = "hmi-popup";
      this.window.setAttribute("data-part", "popup");
      this.window.setAttribute("role", "dialog");
      this.window.setAttribute("aria-label", model.title);
      this.window.style.setProperty("--hmi-popup-width", `${model.size[0]}px`);
      const header = document2.createElement("header");
      header.className = "hmi-popup-header";
      this.header = header;
      const heading = document2.createElement("div");
      heading.className = "hmi-popup-heading";
      const title = document2.createElement("h2");
      title.setAttribute("data-part", "popup-title");
      title.textContent = model.title;
      heading.append(title);
      if (model.description) {
        const description = document2.createElement("p");
        description.setAttribute("data-part", "popup-description");
        description.textContent = model.description;
        heading.append(description);
      }
      header.append(heading);
      this.settingsButton = model.settings_instance ? this.button(say("Settings"), "settings", say("Equipment settings"), () => {
        void operation.settings.open(name, model.title);
      }) : void 0;
      this.showSettingsButton();
      if (model.pinnable)
        header.append(this.button(say("Pin"), "pin", say("Keep open beside the page"), () => this.pin()));
      header.append(this.button("\u2715", "close", say("Close"), () => this.close()));
      this.surface = document2.createElement("div");
      this.surface.className = "hmi-popup-surface";
      this.surface.style.setProperty("--hmi-popup-ratio", `${model.size[0]} / ${model.size[1]}`);
      this.window.append(header, this.surface);
      this.backdrop.append(this.window);
      root.append(this.backdrop);
      this.shown = { name, model, roles, formats };
      this.layoutSize = model.size;
      this.store = new LiveValueStore({ trendSpansMs: trendSpans(model) });
      this.trends = new TrendActions(
        () => this.shown.model,
        this.store,
        (url) => host2.fetchJson(url),
        this.surface,
        () => host2.now()
      );
      this.commands = operation.popupSurface(
        this.shown,
        () => this.redraw(),
        (path) => this.store.frame(host2.now()).values[path]
      );
      this.surface.addEventListener("click", (event) => this.clicked(event));
      this.surface.addEventListener("pointerdown", (event) => {
        operation.overlay.touched = event.pointerType === "touch";
        const id = this.objectOf(event).id;
        if (id && this.trends.press(id, this.at(event), event.target)) {
          event.preventDefault();
          this.redraw();
          return;
        }
        this.dragging = id !== void 0 && id !== null && this.commands.press(id, this.at(event));
        if (this.dragging) event.preventDefault();
      });
      this.surface.addEventListener(
        "wheel",
        (event) => {
          const id = event.target?.closest?.("[data-object]")?.getAttribute("data-object");
          if (id && this.trends.wheel(id, this.at(event), event.deltaY)) {
            event.preventDefault();
            this.redraw();
          }
        },
        { passive: false }
      );
      const pointer = document2.defaultView ?? document2;
      const move = (event) => {
        const over = event.target?.closest?.("[data-object]")?.getAttribute("data-object") ?? void 0;
        if (this.trends.drag(this.at(event)) || this.trends.hover(over, this.at(event)))
          this.redraw();
        if (this.dragging) this.commands.drag(this.at(event));
      };
      const release = (event) => {
        if (this.trends.release(this.at(event))) this.redraw();
        if (!this.dragging) return;
        this.dragging = false;
        this.commands.release(this.at(event));
      };
      const resized = () => this.redraw();
      pointer.addEventListener("pointermove", move);
      pointer.addEventListener("pointerup", release);
      pointer.addEventListener("resize", resized);
      this.cleanup.push(
        () => pointer.removeEventListener("pointermove", move),
        () => pointer.removeEventListener("pointerup", release),
        () => pointer.removeEventListener("resize", resized)
      );
      this.connect();
      this.redraw();
      void loadRecords(host2, model, this.alarms).then(() => this.redraw());
      void loadHistory((url) => host2.fetchJson(url), trendSpans(model), this.store).then(() => this.redraw());
    }
    /** Draws again before the next paint; the header follows the session. */
    redraw() {
      this.showSettingsButton();
      if (this.pending || this.closed) return;
      this.pending = true;
      const { host: host2 } = this.popups.context;
      host2.schedule(() => {
        this.pending = false;
        if (!this.closed) this.render();
      });
    }
    /** The Settings button stands in the header, after the title, only while an Engineer is
     * signed in; Viewers and Operators do not see it (§21.4 item 1). */
    showSettingsButton() {
      const button2 = this.settingsButton;
      if (!button2) return;
      const shown = this.popups.context.operation.session.mayChangeSettings;
      const placed = button2.parentElement === this.header;
      if (shown && !placed) this.header.querySelector(".hmi-popup-heading")?.after(button2);
      else if (!shown && placed) button2.remove();
    }
    /** Pinned, the popup stays open beside the page, which can be used again. */
    pin() {
      this.popups.pinned().append(this.window);
      this.backdrop.remove();
      this.window.setAttribute("data-pinned", "true");
      this.window.querySelector('[data-action="pin"]')?.remove();
    }
    close() {
      if (this.closed) return;
      this.closed = true;
      this.valuePaint.dispose();
      this.dragging = false;
      this.cleanup.forEach((remove) => remove());
      if (this.socket) {
        this.socket.onmessage = null;
        this.socket.onclose = null;
        this.socket.close();
      }
      this.backdrop.remove();
      this.window.remove();
      this.popups.context.operation.closePopupSurface(this.commands);
      this.popups.forget(this);
    }
    /**
     * The popup laid out for the screen. A phone display (§4 item 11) lays a popup out as a page is
     * in a smaller page area (§4 item 5) when the screen allows it less than its design width or
     * height, so its controls keep their sizes and it scrolls. So does any other display whose
     * window is too short for the popup (a phone turned sideways, §4 item 9), under a header that
     * stays in view. Otherwise the popup is drawn as designed and scaled to the window.
     */
    layout() {
      const { drawing } = this.popups.context;
      const view = this.window.ownerDocument.defaultView;
      const room = (view?.innerHeight ?? 0) - POPUP_MARGIN - this.header.offsetHeight;
      const [designWidth, designHeight] = this.model.size;
      const holds2 = this.window.clientWidth * designHeight <= room * designWidth;
      const phone = isPhone(view);
      const width = room > 0 && (phone || !holds2) ? this.surface.clientWidth : 0;
      if (width <= 0) {
        this.laidOut = void 0;
        this.surface.classList.remove("hmi-scroll");
        this.shown.model = this.model;
        this.layoutSize = this.model.size;
        return { page: this.model, size: this.model.size, fit: true };
      }
      if (this.laidOut?.area[0] !== width || this.laidOut.area[1] !== room || this.laidOut.phone !== phone)
        this.laidOut = {
          area: [width, room],
          phone,
          adapted: drawing.adaptPage(this.model, this.model.size, [width, room], { phone, speech: displaySpeech() })
        };
      const adapted = this.laidOut.adapted;
      this.shown.model = screenCoordinates(adapted.page);
      this.layoutSize = adapted.size;
      this.surface.classList.toggle("hmi-scroll", !adapted.fit);
      return adapted;
    }
    render() {
      const { host: host2, drawing, operation } = this.popups.context;
      const adapted = this.layout();
      const frame = {
        size: adapted.size,
        phone: isPhone(this.window.ownerDocument.defaultView),
        formats: this.formats,
        ...this.store.frame(host2.now()),
        commands: this.commands.states(),
        drafts: this.commands.drafts(),
        readOnly: operation.readOnly,
        locked: this.commands.locked(),
        trendViews: this.trends.views,
        asset: host2.asset ?? assetUrl,
        ...displaySpeech(),
        alarms: this.alarms.frame(this.store.isStale(host2.now()), operation.alarms.pendingActions())
      };
      this.drawn = patchSurface(
        this.surface,
        drawing.drawPage(adapted.page, frame),
        drawing.renderToString,
        this.drawn,
        this.valuePaint
      );
      this.valuePaint.flush();
    }
    connect() {
      const { host: host2 } = this.popups.context;
      const query = this.name.startsWith(FACEPLATE) ? `faceplate=${encodeURIComponent(this.name.slice(FACEPLATE.length))}` : `popup=${encodeURIComponent(this.name)}`;
      const opened = host2.openSocket(socketUrl(host2.location, query));
      this.socket = opened;
      opened.onmessage = (event) => {
        const message = parseMessage(event.data);
        if (!message || "session" in message || "command" in message || "bundle" in message || "simulation" in message)
          return;
        if ("alarms" in message || "events" in message) {
          this.alarms.receive(message);
          this.redraw();
          return;
        }
        this.store.receive(message, host2.now());
        this.redraw();
      };
      opened.onclose = () => {
        this.store.disconnected(host2.now());
        this.redraw();
        host2.later(RECONNECT_MS, () => {
          if (!this.closed) this.connect();
        });
      };
    }
    /** The object an event is for: the one under its target, or on a phone display, where the touch
     * areas of small objects overlap, the one whose drawing is nearest the press (§4 item 5). */
    objectOf(event) {
      const clicked = event.target;
      const own = clicked?.closest?.("[data-object]");
      const ownId = own?.getAttribute("data-object") ?? void 0;
      if (clicked?.getAttribute?.("data-touch") !== "true") return { id: ownId, element: own };
      const point = this.at(event);
      const id = pressedObject(this.shown.model.object, point.x, point.y) ?? ownId;
      if (id === ownId) return { id, element: own };
      return {
        id,
        element: [...this.surface.querySelectorAll("[data-object]")].find((e) => e.getAttribute("data-object") === id)
      };
    }
    clicked(event) {
      const clicked = event.target;
      const { id, element: target } = this.objectOf(event);
      if (!id) return;
      if (this.trends.click(clicked, id, () => this.redraw())) return;
      if (this.popups.context.operation.alarms.click(clicked, id, this.alarms, () => this.redraw())) return;
      const follow = target?.getAttribute("data-click");
      if (follow) {
        this.popups.context.follow(follow, id, `popup:${this.name}`);
        return;
      }
      const option = clicked?.closest?.("[data-option]")?.getAttribute("data-option") ?? void 0;
      this.commands.click(id, option);
    }
    at(event) {
      return designPoint(this.surface, this.layoutSize, event);
    }
    button(text2, action, label, run2) {
      const created = this.window.ownerDocument.createElement("button");
      created.type = "button";
      created.textContent = text2;
      created.title = label;
      created.setAttribute("aria-label", label);
      created.setAttribute("data-action", action);
      created.addEventListener("click", run2);
      return created;
    }
  };

  // src/hmiBuilder/display/runtimeDisplay.ts
  var FONT_URL = "/hmi/assets/fonts/InterVariable.woff2";
  var RECONNECT_MS2 = 2e3;
  var REDRAW_MS = 1e3;
  var DISPLAY_CSS = `
@keyframes hmi-blink { 50% { opacity: 0.25; } }
.hmi-blink { animation: hmi-blink 1s step-end infinite; }
.hmi-surface { width: 100%; height: 100%; }
.hmi-surface > svg { display: block; width: 100%; height: 100%; }
.hmi-surface.hmi-scroll { overflow: auto; }
.hmi-surface.hmi-scroll > svg { width: auto; height: auto; }
/* The width a page is laid out for must not depend on whether its scrollbar shows (\xA74 item 5). */
@media ${PHONE_QUERY} { .hmi-surface.hmi-scroll { scrollbar-gutter: stable; } }
.hmi-message { box-sizing: border-box; min-height: 100%; display: grid; place-items: center; padding: 32px; }
.hmi-message section { max-width: 720px; padding: 28px 32px; border-radius: 16px; background: var(--hmi-surface); border: 1px solid var(--hmi-border); }
.hmi-message h1 { margin: 0 0 12px; font: 650 22px var(--hmi-font); color: var(--hmi-text); }
.hmi-message p { margin: 6px 0 0; font: 14px/1.5 ui-monospace, SFMono-Regular, Menlo, Consolas, monospace; color: var(--hmi-muted); }
`;
  var LANGUAGE_KEY = "trust-hmi-language";
  var THEME_KEY = "trust-hmi-theme";
  async function startDisplay(container, host2, drawing, signal) {
    if (signal?.aborted) return;
    const address = `${host2.location.pathname}${host2.location.search ?? ""}${host2.location.hash ?? ""}`;
    const asked = host2.recall?.(LANGUAGE_KEY);
    const query = [`link=${encodeURIComponent(address)}`, asked ? `lang=${encodeURIComponent(asked)}` : void 0].filter((part) => part !== void 0).join("&");
    const url = `/api/hmi/page?${query}`;
    let answer;
    try {
      answer = await host2.fetchJson(url);
    } catch (error) {
      if (signal?.aborted) return;
      showMessage(container, drawing, say("The runtime cannot be reached"), [String(error)]);
      return;
    }
    if (signal?.aborted) return;
    const data = answer.body;
    setSpeech(data?.texts ?? {}, data?.language ?? "en");
    container.ownerDocument.documentElement.setAttribute("lang", data?.language ?? "en");
    if (answer.status !== 200 || !data?.screen || !data.page) {
      const lines = [
        ...data?.hint ? [data.hint] : [],
        ...(data?.errors ?? []).map((error) => `${error.file}:${error.line}: ${error.message}`)
      ];
      const heading = data?.error ?? (lines.length > 0 ? say("This page does not load") : say("There is no page to show"));
      showMessage(container, drawing, heading, lines);
      return;
    }
    const { screen, page } = data;
    drawing.registerSymbols(data.symbols ?? []);
    const document2 = container.ownerDocument;
    const kept = host2.recall?.(THEME_KEY);
    let theme = kept === "dark" || kept === "light" ? kept : screen.theme ?? "light";
    container.classList.add(`hmi-theme-${theme}`);
    const style = document2.createElement("style");
    style.textContent = drawing.tokensCss(screen.colors ?? {}, FONT_URL) + DISPLAY_CSS + MOTION_LAYER_CSS + OPERATE_CSS + FRAME_CSS + POPUP_CSS + SETTINGS_CSS + TREND_CSS + EQUIPMENT_FOCUS_CSS;
    container.append(style);
    const languages = data.languages ?? [];
    const link2 = data.link;
    const language2 = languages.length > 1 && link2?.pinned !== true ? {
      current: data.language ?? languages[0].tag,
      languages,
      choose: (tag) => {
        host2.remember?.(LANGUAGE_KEY, tag);
        host2.reload();
      }
    } : void 0;
    const frame = buildFrame(container, data, page.name, translate(page.model.title), language2, host2.asset, signal);
    if (frame.topBar) {
      const toggle = document2.createElement("button");
      toggle.type = "button";
      toggle.className = "hmi-theme-switch";
      toggle.setAttribute("data-action", "theme");
      const offer = () => {
        const label = say(theme === "dark" ? "Day" : "Night");
        toggle.textContent = theme === "dark" ? "\u2600" : "\u263E";
        toggle.setAttribute("aria-label", label);
        toggle.title = label;
      };
      offer();
      toggle.addEventListener("click", () => {
        container.classList.remove(`hmi-theme-${theme}`);
        theme = theme === "dark" ? "light" : "dark";
        container.classList.add(`hmi-theme-${theme}`);
        host2.remember?.(THEME_KEY, theme);
        offer();
      });
      frame.sessionSlot?.before(toggle);
    }
    const surface = document2.createElement("div");
    surface.className = "hmi-surface";
    frame.main.append(surface);
    const motion = new MotionLayer(surface);
    const placedModels = Object.values(data.faceplates ?? {}).flatMap((placed) => placed ? [placed.model] : []);
    const store = new LiveValueStore({ trendSpansMs: trendSpans(page.model, placedModels) });
    const save = (name, text2) => host2.download?.(name, text2);
    const trends = new TrendActions(
      () => shown.model,
      store,
      (url2) => host2.fetchJson(url2),
      surface,
      () => host2.now(),
      {},
      save,
      (id) => expandTrend(id)
    );
    let expanded;
    const onPhone = () => isPhone(document2.defaultView);
    const expandedArea = (inner) => onPhone() && inner.clientWidth > 0 && inner.clientHeight > 0 ? [inner.clientWidth, inner.clientHeight] : screen.size;
    const expandedModel = (objectId, inner) => {
      const object = shown.model.object.find((candidate) => candidate.id === objectId);
      const [width, height] = expandedArea(inner);
      const margin = onPhone() ? 8 : 24;
      return {
        title: "",
        object: object ? [{ ...object, at: [margin, margin], size: [width - 2 * margin, height - 2 * margin] }] : [],
        pipe: []
      };
    };
    function expandTrend(objectId) {
      expanded?.layer.remove();
      const layer = document2.createElement("div");
      layer.className = "hmi-trend-expanded";
      layer.setAttribute("data-part", "trend-expanded");
      const close = document2.createElement("button");
      close.type = "button";
      close.className = "hmi-trend-close";
      close.setAttribute("data-action", "close");
      close.setAttribute("aria-label", say("Close"));
      close.textContent = "\u2715";
      const inner = document2.createElement("div");
      inner.className = "hmi-trend-surface";
      layer.append(close, inner);
      container.append(layer);
      const local = new TrendActions(
        () => expandedModel(objectId, inner),
        store,
        (url2) => host2.fetchJson(url2),
        inner,
        () => host2.now(),
        trends.views,
        save
      );
      const atIn = (event) => designPoint(inner, expandedArea(inner), event);
      const idOf = (event) => event.target?.closest?.("[data-object]")?.getAttribute("data-object") ?? void 0;
      close.addEventListener("click", () => {
        layer.remove();
        expanded = void 0;
        redraw();
      });
      inner.addEventListener("click", (event) => void local.click(event.target, idOf(event), redraw));
      inner.addEventListener("pointerdown", (event) => {
        const id = idOf(event);
        if (id && local.press(id, atIn(event), event.target)) {
          event.preventDefault();
          redraw();
        }
      });
      inner.addEventListener(
        "wheel",
        (event) => {
          const id = idOf(event);
          if (id && local.wheel(id, atIn(event), event.deltaY)) {
            event.preventDefault();
            redraw();
          }
        },
        { passive: false }
      );
      expanded = { objectId, layer, inner, trends: local, at: atIn };
      redraw();
    }
    const alarms = new AlarmView(frame.alarms ? host2.sounds : void 0);
    frame.alarms?.silence.addEventListener("click", () => {
      alarms.silence();
      redraw();
    });
    const painting = {
      mark: (priority) => drawing.renderToString(drawing.priorityMarkImage(priority, 18)),
      time: timeOfDay
    };
    const valuePaint = new ValuePaintQueue(
      (callback) => host2.schedule(callback),
      (element2, before, after) => updateNode(element2, before, after, drawing.renderToString)
    );
    let pending = false;
    let lastRenderedAt = Number.NEGATIVE_INFINITY;
    let drawn;
    const shown = { name: page.name, model: page.model, roles: data.roles ?? {}, formats: data.formats };
    let layout = { size: screen.size, fit: true };
    let laidOut;
    const render = () => {
      if (signal?.aborted) return;
      pending = false;
      lastRenderedAt = host2.now();
      const area = surface.clientWidth > 0 && surface.clientHeight > 0 ? [surface.clientWidth, surface.clientHeight] : screen.size;
      const phone = onPhone();
      if (laidOut?.area[0] !== area[0] || laidOut.area[1] !== area[1] || laidOut.phone !== phone)
        laidOut = {
          area,
          phone,
          adapted: drawing.adaptPage(page.model, screen.size, area, {
            phone,
            placed: placedFaceplates.models(),
            speech: displaySpeech()
          })
        };
      const adapted = laidOut.adapted;
      shown.model = screenCoordinates(adapted.page);
      layout = adapted;
      surface.classList.toggle("hmi-scroll", !adapted.fit);
      const drawFrame = {
        currentPage: page.name,
        size: adapted.size,
        phone,
        formats: data.formats,
        ...store.frame(host2.now()),
        commands: operation.states(),
        readOnly: operation.readOnly,
        locked: operation.locked(),
        trendViews: trends.views,
        drafts: operation.drafts(),
        placed: placedFaceplates.frame(),
        asset: host2.asset ?? assetUrl,
        ...displaySpeech(),
        alarms: alarms.frame(store.isStale(host2.now()), operation.alarms.pendingActions())
      };
      drawn = patchSurface(surface, drawing.drawPage(adapted.page, drawFrame), drawing.renderToString, drawn, valuePaint);
      valuePaint.flush();
      equipmentFocus.apply(surface);
      if (expanded)
        expanded.inner.innerHTML = drawing.renderToString(
          drawing.drawPage(expandedModel(expanded.objectId, expanded.inner), {
            ...drawFrame,
            size: expandedArea(expanded.inner)
          })
        );
      motion.sync();
      if (frame.alarms) alarms.drawTopBar(frame.alarms, store.isStale(host2.now()), painting);
    };
    const redraw = () => {
      if (signal?.aborted) return;
      popups?.redraw();
      if (!pending) {
        pending = true;
        host2.schedule(render);
      }
    };
    const equipmentFocus = new EquipmentFocus(host2, redraw, link2?.focus);
    let socket;
    const cleanup = [];
    signal?.addEventListener(
      "abort",
      () => {
        valuePaint.dispose();
        if (socket) {
          socket.onmessage = null;
          socket.onclose = null;
          socket.close();
        }
        host2.sounds?.stop();
        cleanup.forEach((remove) => remove());
      },
      { once: true }
    );
    const listen = (target, name, handler) => {
      target?.addEventListener(name, handler);
      cleanup.push(() => target?.removeEventListener(name, handler));
    };
    const reconnect = () => {
      if (socket) {
        socket.onclose = null;
        socket.close();
      }
      connect();
    };
    const operation = new Operation(
      container,
      host2,
      shown,
      data.bundle ?? "",
      () => redraw(),
      (path) => store.frame(host2.now()).values[path],
      () => reconnect(),
      frame.sessionSlot,
      painting.mark
    );
    const follow = (target, object, source) => {
      const [kind, name] = [target.slice(0, target.indexOf(":")), target.slice(target.indexOf(":") + 1)];
      if (kind === "page") host2.navigate(`/hmi/${encodeURIComponent(name)}`);
      else if (kind === "popup") void popups?.open(name);
      else if (kind === "faceplate") void popups?.openFaceplate(`${source}/${object}`, name);
    };
    const popups = new Popups(container, host2, drawing, operation, follow);
    cleanup.push(() => popups.dispose());
    const placedFaceplates = new PlacedFaceplates(
      data.faceplates ?? {},
      operation,
      () => redraw(),
      (path) => store.frame(host2.now()).values[path],
      () => shown.model,
      onPhone
    );
    const at = (event) => designPoint(surface, layout.size, event);
    const objectOf = (event) => {
      const clicked = event.target;
      const own = clicked?.closest?.("[data-object]");
      if (clicked?.getAttribute?.("data-touch") !== "true")
        return { id: own?.getAttribute("data-object") ?? void 0, element: own };
      const point = at(event);
      const id = pressedObject(shown.model.object, point.x, point.y) ?? own?.getAttribute("data-object") ?? void 0;
      if (id === own?.getAttribute("data-object")) return { id, element: own };
      return {
        id,
        element: [...surface.querySelectorAll("[data-object]")].find((e) => e.getAttribute("data-object") === id)
      };
    };
    surface.addEventListener("click", (event) => {
      const clicked = event.target;
      if (placedFaceplates.click(clicked, clicked?.closest?.("[data-option]")?.getAttribute("data-option") ?? void 0))
        return;
      const { id, element: target } = objectOf(event);
      if (trends.click(clicked, id ?? void 0, redraw)) return;
      if (operation.alarms.click(clicked, id ?? void 0, alarms, redraw)) return;
      const option = clicked?.closest?.("[data-option]")?.getAttribute("data-option") ?? void 0;
      const goes = target?.getAttribute("data-click");
      if (goes && id) follow(goes, id, page.name);
      else if (id) operation.click(id, option);
    });
    surface.addEventListener("pointerdown", (event) => {
      operation.overlay.touched = event.pointerType === "touch";
      const { id } = objectOf(event);
      if (placedFaceplates.press(event.target, at(event))) event.preventDefault();
      else if (id && trends.press(id, at(event), event.target)) {
        event.preventDefault();
        redraw();
      } else if (id && operation.press(id, at(event))) event.preventDefault();
    });
    surface.addEventListener(
      "wheel",
      (event) => {
        const id = event.target?.closest?.("[data-object]")?.getAttribute("data-object");
        if (id && trends.wheel(id, at(event), event.deltaY)) {
          event.preventDefault();
          redraw();
        }
      },
      { passive: false }
    );
    const view = document2.defaultView ?? void 0;
    listen(view, "resize", () => redraw());
    const pointerTarget = view ?? document2;
    listen(pointerTarget, "pointermove", (event) => {
      const over = event.target?.closest?.("[data-object]")?.getAttribute("data-object") ?? void 0;
      const open = expanded;
      if (open) {
        const inside = open.inner.contains(event.target);
        if (open.trends.drag(open.at(event)) || open.trends.hover(inside ? over : void 0, open.at(event)))
          redraw();
      } else if (trends.drag(at(event)) || trends.hover(over, at(event))) redraw();
      operation.drag(at(event));
      placedFaceplates.drag(at(event));
    });
    listen(pointerTarget, "pointerup", (event) => {
      if (expanded?.trends.release(expanded.at(event)) || trends.release(at(event))) redraw();
      operation.release(at(event));
      placedFaceplates.release(at(event));
    });
    await operation.start();
    if (signal?.aborted) return;
    const unfollowed = linkMessage(link2);
    if (unfollowed) operation.overlay.showLinkMessage(unfollowed);
    if (link2?.kind === "faceplate" && link2.faceplate)
      void popups.openFaceplate(link2.faceplate, link2.name ?? link2.faceplate);
    await loadRecords(host2, page.model, alarms);
    if (signal?.aborted) return;
    await loadHistory((url2) => host2.fetchJson(url2), trendSpans(page.model, placedModels), store);
    if (signal?.aborted) return;
    const connect = () => {
      if (signal?.aborted) return;
      const opened = host2.openSocket(socketUrl(host2.location, `page=${encodeURIComponent(page.name)}`));
      socket = opened;
      opened.onmessage = (event) => {
        if (signal?.aborted) return;
        const message = parseMessage(event.data);
        if (!message) return;
        if ("session" in message || "command" in message || "bundle" in message) {
          operation.receive(message);
          return;
        }
        if ("alarms" in message || "events" in message) {
          alarms.receive(message);
          if ("alarms" in message) operation.alarms.listed();
          redraw();
          return;
        }
        if ("simulation" in message) {
          showSimulation(frame.simulation, message.simulation);
          return;
        }
        store.receive(message, host2.now());
        redraw();
      };
      opened.onclose = () => {
        if (signal?.aborted) return;
        store.disconnected(host2.now());
        redraw();
        host2.later(RECONNECT_MS2, connect);
      };
    };
    const tick = () => {
      if (signal?.aborted) return;
      const now = host2.now();
      frame.tick(now);
      if (store.isStale(now) || now - lastRenderedAt >= REDRAW_MS) redraw();
      host2.later(REDRAW_MS, tick);
    };
    connect();
    frame.tick(host2.now());
    host2.later(REDRAW_MS, tick);
    redraw();
  }
  function linkMessage(link2) {
    const name = link2?.name ?? "";
    switch (link2?.kind) {
      case "unknown_page":
        return say('This link names the page "{name}", but this project has no such page. The start page is shown.', {
          name
        });
      case "unknown_instance":
        return say(
          'This link names the equipment "{name}", but no page of this project opens a panel for it. The start page is shown.',
          { name }
        );
      case "refused":
        return say(
          "This link cannot be opened here: it is not a link to a page or to equipment. The start page is shown."
        );
      default:
        return void 0;
    }
  }
  function showMessage(container, drawing, heading, lines) {
    const document2 = container.ownerDocument;
    container.classList.add("hmi-theme-dark");
    const style = document2.createElement("style");
    style.textContent = drawing.tokensCss({}, FONT_URL) + DISPLAY_CSS;
    const box = document2.createElement("div");
    box.className = "hmi-message";
    const section = document2.createElement("section");
    const title = document2.createElement("h1");
    title.textContent = heading;
    section.append(title);
    for (const line of lines) {
      const paragraph = document2.createElement("p");
      paragraph.textContent = line;
      section.append(paragraph);
    }
    box.append(section);
    container.append(style, box);
  }

  // src/hmiBuilder/display/webview/runtimeDisplayMain.ts
  var host = {
    location: window.location,
    // A browser's choices, such as its language (§14.5); storage can be off, then nothing is kept.
    remember(key, value) {
      try {
        window.localStorage.setItem(key, value);
      } catch {
      }
    },
    recall(key) {
      try {
        return window.localStorage.getItem(key) ?? void 0;
      } catch {
        return void 0;
      }
    },
    async fetchJson(url) {
      const response = await fetch(url, { cache: "no-store", headers: { Accept: "application/json" } });
      const body = await response.json().catch(() => null);
      return { status: response.status, body };
    },
    async postJson(url, body) {
      const response = await fetch(url, {
        method: "POST",
        cache: "no-store",
        credentials: "same-origin",
        headers: { "Content-Type": "application/json", Accept: "application/json" },
        body: JSON.stringify(body)
      });
      const answer = await response.json().catch(() => null);
      return { status: response.status, body: answer };
    },
    openSocket(url) {
      const socket = new WebSocket(url);
      const stream = { onmessage: null, onclose: null, close: () => socket.close() };
      socket.onmessage = (event) => stream.onmessage?.({ data: event.data });
      socket.onclose = () => stream.onclose?.();
      return stream;
    },
    now: () => Date.now(),
    schedule: (callback) => {
      window.requestAnimationFrame(() => callback());
    },
    later: (milliseconds, callback) => {
      window.setTimeout(callback, milliseconds);
    },
    reload: () => window.location.reload(),
    navigate: (url) => window.location.assign(url),
    sounds: browserSounds(window),
    download(name, text2) {
      const url = URL.createObjectURL(new Blob([text2], { type: "text/csv" }));
      const link2 = document.createElement("a");
      link2.href = url;
      link2.download = name;
      document.body.append(link2);
      link2.click();
      link2.remove();
      window.setTimeout(() => URL.revokeObjectURL(url), 1e3);
    }
  };
  function start() {
    const container = document.getElementById("hmi");
    if (container) void startDisplay(container, host, TrustHmiDrawing);
  }
  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", start);
  else start();
})();
