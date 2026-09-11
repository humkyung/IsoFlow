// IdfParser.java — PDS 계열 IDF 를 PCF 와 동일한 IR 로 흡수한다
package co.atools.isoflow.engine.parser;

import co.atools.isoflow.engine.diagnostic.DiagnosticCodes;
import co.atools.isoflow.engine.diagnostic.Diagnostics;
import co.atools.isoflow.engine.geometry.Axis6;
import co.atools.isoflow.engine.geometry.AxisClassifier;
import co.atools.isoflow.engine.model.ComponentType;
import co.atools.isoflow.engine.model.MaterialItem;
import co.atools.isoflow.engine.model.Pipeline;
import co.atools.isoflow.engine.model.PipingComponent;
import co.atools.isoflow.engine.model.Port;
import co.atools.isoflow.engine.model.PortKind;
import co.atools.isoflow.engine.model.Vec3;

import java.io.BufferedReader;
import java.io.IOException;
import java.io.Reader;
import java.util.ArrayList;
import java.util.List;
import java.util.regex.Pattern;

/**
 * IDF 는 PCF 와 성격이 아주 다르다.
 * <ul>
 *   <li>고정 컬럼 수치 레코드 — 키워드가 없다</li>
 *   <li><b>꺾이는 부품이 다리별로 쪼개져 있다</b> (엘보 35/36, 티 45/46/47)</li>
 *   <li><b>그 조각들이 파일에서 붙어 있지 않다</b> — 실샘플에서 티의 47 이 파일 끝에 떨어져 있었다.
 *       그래서 순차 병합이 아니라 좌표를 공유하는 조각끼리 묶는다</li>
 *   <li>자재 정보는 파일 끝 텍스트 블록에 있고 컴포넌트는 <b>순번</b>으로 가리킨다</li>
 *   <li>긴 문자열은 13자씩 잘려 {@code -1} 레코드로 이어진다</li>
 *   <li><b>음수 레코드는 대부분 직전 컴포넌트의 주기다</b> — 전역 속성으로 모으면 마지막 것만 남는다</li>
 * </ul>
 *
 * <p>레코드 뜻은 ISOGEN 이 같은 IDF 로 만든 등각도(정답지)와 대조해 확정했다.
 * 근거 표는 {@code docs/plans/IDF_대조검증_수행목록.md} 에 있다.
 * 그래도 확정하지 못한 항목은 <b>추측해서 채우지 않고</b> 원문 보존 + 진단으로 남긴다.
 *
 * <p><b>보어는 좌표 6개 바로 다음 컬럼</b>({@code head[6]}, 호칭 mm)이고,
 * <b>콤마 뒤 첫 필드는 단위 중량</b>(파이프 kg/m, 나머지 kg/개)이다.
 */
public final class IdfParser {

    private static final Pattern INTEGER = Pattern.compile("-?\\d+");
    /** 같은 점으로 볼 허용오차(mm) */
    private static final double TOLERANCE_MM = 0.5;

    private final Diagnostics diag = new Diagnostics();
    private final Pipeline pipeline = new Pipeline();
    private final List<String> itemCodes = new ArrayList<>();
    private final List<String> descriptions = new ArrayList<>();

    /**
     * 직전에 읽은 <b>이어붙임이 아닌</b> 텍스트 레코드. {@code -1} 이 여기에 붙는다.
     *
     * <p>"목적지 리스트의 마지막 항목"으로 찾으면 안 된다 — 자재 블록({@code -20/-21})은
     * 파일 <b>끝</b>에 있어서 그때 목적지가 마지막 컴포넌트의 주기 리스트라,
     * 자재 설명의 이어붙임이 엉뚱한 부품 주기에 붙고 설명이 13자에서 잘린다.
     */
    private Text lastText;

    public static ParseResult parse(Reader reader) throws IOException {
        return new IdfParser().run(reader);
    }

    /**
     * 텍스트 레코드 한 줄 — {@code -1} 이어붙임이 값 뒤에 계속 붙는다.
     * {@code value} 는 <b>고정폭 필드 원문</b>이라 앞뒤 여백이 남아 있다.
     * 조각 경계의 공백이 데이터일 수 있어 붙이는 동안은 다듬지 않는다.
     */
    private static final class Text {
        final int code;
        String value;

        Text(int code, String value) {
            this.code = code;
            this.value = value;
        }

        /** 다 이어 붙인 뒤 쓸 값 */
        String trimmed() {
            return value.trim();
        }
    }

    /** 텍스트 값 필드의 컬럼 범위 — 4자 코드 + 공백 2 뒤의 13자 */
    private static final int TEXT_FIELD_FROM = 6;
    private static final int TEXT_FIELD_TO = 19;

    /**
     * 컴포넌트 레코드 한 줄.
     * {@code boreMm} 은 다리마다 다를 수 있다 — 리듀싱 티는 런 500 / 분기 300 처럼 조각별로 실려 온다.
     * {@code unitWeightKg} 는 파이프면 kg/m, 나머지는 kg/개다.
     * {@code texts} 는 <b>이 레코드 뒤에 붙은 주기</b>다.
     */
    private static final class Raw {
        final int code;
        final Vec3 start;
        final Vec3 end;
        final Integer itemIndex;
        final Double boreMm;
        final Double unitWeightKg;
        final String field10;
        final String skey;
        final Double angleDeg;
        final String trailing;
        final int lineNo;
        final List<Text> texts = new ArrayList<>();

        Raw(int code, Vec3 start, Vec3 end, Integer itemIndex, Double boreMm, Double unitWeightKg,
            String field10, String skey, Double angleDeg, String trailing, int lineNo) {
            this.code = code;
            this.start = start;
            this.end = end;
            this.itemIndex = itemIndex;
            this.boreMm = boreMm;
            this.unitWeightKg = unitWeightKg;
            this.field10 = field10;
            this.skey = skey;
            this.angleDeg = angleDeg;
            this.trailing = trailing;
            this.lineNo = lineNo;
        }

        double length() {
            return start.distanceTo(end);
        }

        boolean allZero() {
            return start.equals(Vec3.ZERO) && end.equals(Vec3.ZERO);
        }
    }

    /** 여러 조각이 모여 하나가 되는 부품 */
    private static final class Group {
        final int headCode;
        final ComponentType type;
        final List<Raw> legs = new ArrayList<>();

        Group(int headCode, ComponentType type) {
            this.headCode = headCode;
            this.type = type;
        }

        boolean touches(Raw r) {
            for (Raw l : legs) {
                if (near(l.start, r.start) || near(l.start, r.end)
                        || near(l.end, r.start) || near(l.end, r.end)) return true;
            }
            return false;
        }

        String skey() {
            for (Raw l : legs) if (l.skey != null) return l.skey;
            return null;
        }
    }

    /**
     * 연결처 참조 주기 한 벌 — {@code 149}(참조점) + {@code 151}(대상까지의 벡터) + {@code 153}(표기 종류).
     * 컴포넌트가 아니라 <b>종단 주기</b>라서 별도로 모은다.
     */
    private static final class RefGroup {
        Vec3 point;
        Vec3 target;
        String skey;
        String trailing;
        int lineNo;
        final List<Text> texts = new ArrayList<>();
    }

    private ParseResult run(Reader reader) throws IOException {
        List<Text> headerTexts = new ArrayList<>();
        List<Raw> raws = new ArrayList<>();
        List<RefGroup> refGroups = new ArrayList<>();

        // 음수 레코드가 흘러 들어갈 자리. 컴포넌트/참조 레코드를 만날 때마다 갈아탄다
        List<Text> textSink = headerTexts;
        RefGroup pendingRef = null;

        try (BufferedReader br = new BufferedReader(reader)) {
            String line;
            int lineNo = 0;
            while ((line = br.readLine()) != null) {
                lineNo++;
                String s = line.stripTrailing();
                if (s.isBlank()) continue;

                Integer code = codeOf(s);
                if (code == null) continue;                       // 헤더/옵션 블록
                if (code < 0) {
                    // 원문 줄을 넘긴다 — 고정폭 필드의 공백이 데이터라 미리 다듬으면 안 된다
                    readText(headerTexts, textSink, code, line, lineNo);
                    continue;
                }
                if (!s.contains(",")) continue;                   // 컴포넌트 레코드가 아니다

                if (code == IdfRecordMap.PLANT_ORIGIN) {
                    readPlantOrigin(s, lineNo);
                    continue;
                }
                if (IdfRecordMap.isControl(code)) continue;

                Raw r = readFields(code, s, lineNo);
                if (r == null) continue;

                // 좌표가 전부 0 인 code 0 은 제어용이다. 좌표가 실린 것은 직전 부품의 추가 다리다
                if (code == 0 && IdfRecordMap.isControlZero(r.allZero())) continue;

                if (IdfRecordMap.isReferenceGroup(code)) {
                    if (code == IdfRecordMap.REF_POINT || pendingRef == null) {
                        pendingRef = new RefGroup();
                        pendingRef.lineNo = lineNo;
                        refGroups.add(pendingRef);
                    }
                    if (code == IdfRecordMap.REF_POINT) {
                        pendingRef.point = r.start;
                    } else if (code == IdfRecordMap.REF_VECTOR) {
                        if (pendingRef.point == null) pendingRef.point = r.start;
                        pendingRef.target = r.end;
                    } else {
                        pendingRef.skey = r.skey;
                        pendingRef.trailing = r.trailing;
                    }
                    textSink = pendingRef.texts;
                    continue;
                }

                raws.add(r);
                textSink = r.texts;
                pendingRef = null;
            }
        }

        applyHeaderTexts(headerTexts);
        for (Group g : groupLegs(raws)) buildComponent(g);
        for (RefGroup g : refGroups) buildReference(g);

        if (pipeline.lineNumber() == null) diag.warn(DiagnosticCodes.NO_PIPELINE_REFERENCE, 0);
        return new ParseResult(pipeline, diag);
    }

    // ─────────────────────────── 조각 묶기 ───────────────────────────

    /**
     * 머리 코드로 그룹을 열고, 이어지는 조각은 <b>좌표를 공유하는</b> 그룹에 붙인다.
     * 파일 순서를 믿으면 안 된다 — 실샘플에서 티의 세 번째 조각이 멀리 떨어져 있었다.
     */
    private List<Group> groupLegs(List<Raw> raws) {
        List<Group> groups = new ArrayList<>();

        for (Raw r : raws) {
            // 좌표가 실린 code 0 은 머리 코드가 없다 — SKEY 가 같고 좌표가 닿는 그룹을 찾아 붙인다.
            // (코퍼스에서는 FIFL 스트레이너의 바스켓 방향이 이 형태로 온다)
            if (r.code == 0) {
                Group target = findBySkeyAndTouch(groups, r);
                if (target == null) {
                    diag.warn(DiagnosticCodes.IDF_ORPHAN_LEG, r.lineNo, "record", r.code);
                    target = new Group(0, ComponentType.UNKNOWN);
                    groups.add(target);
                }
                target.legs.add(r);
                continue;
            }

            if (IdfRecordMap.continuesComponent(r.code)) {
                Integer head = IdfRecordMap.headOf(r.code);
                Group target = null;
                // 뒤에서부터 찾아 가장 가까운(최근) 그룹에 붙인다
                for (int i = groups.size() - 1; i >= 0; i--) {
                    Group g = groups.get(i);
                    if (g.headCode == head && g.touches(r)) {
                        target = g;
                        break;
                    }
                }
                if (target == null) {
                    // 짝을 못 찾았다 — 조용히 버리지 않고 단독 그룹으로 남긴다
                    diag.warn(DiagnosticCodes.IDF_ORPHAN_LEG, r.lineNo, "record", r.code);
                    target = new Group(head, IdfRecordMap.typeOf(head));
                    groups.add(target);
                }
                target.legs.add(r);
                continue;
            }

            ComponentType type = IdfRecordMap.typeOf(r.code);
            if (type == null) {
                diag.warn(DiagnosticCodes.UNKNOWN_COMPONENT, r.lineNo, "keyword", "IDF-" + r.code);
                type = ComponentType.UNKNOWN;
            }
            Group g = new Group(r.code, type);
            g.legs.add(r);
            groups.add(g);
        }
        return groups;
    }

    /** SKEY 가 같고 좌표가 닿는 가장 최근 그룹 */
    private static Group findBySkeyAndTouch(List<Group> groups, Raw r) {
        for (int i = groups.size() - 1; i >= 0; i--) {
            Group g = groups.get(i);
            if (r.skey != null && r.skey.equals(g.skey()) && g.touches(r)) return g;
        }
        return null;
    }

    // ─────────────────────────── 컴포넌트 만들기 ───────────────────────────

    private void buildComponent(Group g) {
        Raw first = g.legs.get(0);
        ComponentType type = refineType(g.type, g.skey());
        // rawKeyword 는 PCF 등가 키워드로 넘긴다 — 하류의 notRendered 판정과 SKEY 폴백이 이 값으로 걸린다.
        // 레코드 코드는 IDF-RECORD 속성에 남는다
        PipingComponent c = new PipingComponent(type, keywordFor(g.headCode, type));
        c.setSourceIndex(first.lineNo);
        c.putAttr("IDF-RECORD", String.valueOf(g.headCode));
        // 정체를 확정하지 못한 필드는 뜻을 추측한 이름 대신 레코드 내 위치로 부른다(passthrough 규약)
        if (!first.field10.isEmpty()) c.putAttr("IDF-FIELD-10", first.field10);
        if (first.trailing != null && !first.trailing.isEmpty()) {
            c.putAttr("IDF-TRAILING", first.trailing);
        }

        for (Raw r : g.legs) {
            if (c.skey() == null && r.skey != null) c.setSkey(r.skey);
            if (c.angleDeg() == null && r.angleDeg != null) c.setAngleDeg(r.angleDeg);
        }
        // field10 이 인접 도면 소속을 뜻하면 그려는 주되 자재표에서 뺀다
        if (IdfRecordMap.FIELD10_OTHER_DRAWING.equals(first.field10)) c.setExcludedFromBom(true);

        applyComponentTexts(c, g);
        linkMaterial(c, materialIndexOf(g));
        applyWeight(c, g);

        List<Raw> legs = g.legs.stream().filter(r -> r.length() > TOLERANCE_MM).toList();

        if (g.type == ComponentType.OLET) {
            // 올렛은 모재 접속점(CENTRE) → 분기(BRANCH1) 스텁이다. 길이 0 조각은 버린다
            Raw stub = legs.isEmpty() ? first : legs.get(0);
            // 보어는 양쪽이 다르다 — 소콜렛 300X50 이면 모재 300, 분기 50.
            // 모재 보어는 길이 0 인 머리 조각(40)에, 분기 보어는 스텁 조각(41)에 실려 있다
            c.addPort(new Port(PortKind.CENTRE, 0, stub.start, first.boreMm, null));
            c.addPort(new Port(PortKind.BRANCH1, 0, stub.end, stub.boreMm, null));
            pipeline.addComponent(c);
            return;
        }
        if (legs.size() <= 1) {
            Raw r = legs.isEmpty() ? first : legs.get(0);
            c.addPort(new Port(PortKind.END, 0, r.start, r.boreMm, null));
            c.addPort(new Port(PortKind.END, 1, r.end, r.boreMm, null));
            pipeline.addComponent(c);
            return;
        }

        boolean junction = isJunction(g.type);

        // 두 조각이 한 축으로 이어 붙은 부품(90+93 밸브, 95+96 신축이음)은 꺾이는 부품이 아니다.
        // 공유점을 CENTRE 로 잡으면 몸통 중간에 가짜 모서리가 생기므로
        // 양 끝을 END 로 펴서 하나의 직선 부품으로 만든다
        if (!junction && isInline(legs)) {
            Raw[] span = outerEnds(legs);
            c.addPort(new Port(PortKind.END, 0, span[0].start, span[0].boreMm, null));
            c.addPort(new Port(PortKind.END, 1, span[1].end, span[1].boreMm, null));
            pipeline.addComponent(c);
            return;
        }

        // 여러 다리 — 공유점이 곧 모서리/분기점이다
        Vec3 hub = sharedPoint(legs);
        if (hub == null) {
            c.addPort(new Port(PortKind.END, 0, first.start, first.boreMm, null));
            c.addPort(new Port(PortKind.END, 1, first.end, first.boreMm, null));
            pipeline.addComponent(c);
            return;
        }
        List<Vec3> tips = new ArrayList<>();
        for (Raw r : legs) tips.add(near(r.start, hub) ? r.end : r.start);

        // 분기 부품이 아닌데 다리가 셋 이상이면(스트레이너 136+137+0) 여분 다리는
        // <b>포트로 만들면 안 된다</b> — 배관이 붙지 않아 DANGLING_PORT 가 뜨고
        // 위상 해석이 있지도 않은 분기를 본다. 흐름 축만 END 로 잡고 방향은 속성으로 남긴다
        if (!junction && legs.size() > 2) {
            int[] run = mostOpposite(hub, tips);
            c.addPort(new Port(PortKind.END, 0, tips.get(run[0]), legs.get(run[0]).boreMm, null));
            c.addPort(new Port(PortKind.END, 1, tips.get(run[1]), legs.get(run[1]).boreMm, null));
            for (int i = 0; i < tips.size(); i++) {
                if (i == run[0] || i == run[1]) continue;
                recordOffsetLeg(c, hub, tips.get(i));
            }
            pipeline.addComponent(c);
            return;
        }

        // CENTRE 는 모서리/분기점일 뿐 연결점이 아니다 — 보어를 넣으면
        // Port.isConnectable() 이 올렛의 모재 접속점으로 오인한다. 보어는 END/BRANCH 에만 싣는다
        c.addPort(new Port(PortKind.CENTRE, 0, hub, null, null));
        // tips 는 legs 순서 그대로다 — 같은 인덱스의 다리에서 그 끝의 보어를 가져온다
        if (tips.size() == 2) {
            c.addPort(new Port(PortKind.END, 0, tips.get(0), legs.get(0).boreMm, null));
            c.addPort(new Port(PortKind.END, 1, tips.get(1), legs.get(1).boreMm, null));
        } else {
            // 3갈래 이상 — 서로 가장 반대 방향인 둘이 런, 나머지가 분기다.
            // 레코드 코드로 정하면 안 된다: 실샘플에서 런이 45+47, 분기가 46 이었다
            int[] run = mostOpposite(hub, tips);
            c.addPort(new Port(PortKind.END, 0, tips.get(run[0]), legs.get(run[0]).boreMm, null));
            c.addPort(new Port(PortKind.END, 1, tips.get(run[1]), legs.get(run[1]).boreMm, null));
            int branch = 0;
            for (int i = 0; i < tips.size(); i++) {
                if (i == run[0] || i == run[1]) continue;
                PortKind kind = branch == 0 ? PortKind.BRANCH1 : PortKind.BRANCH2;
                c.addPort(new Port(kind, 0, tips.get(i), legs.get(i).boreMm, null));
                branch++;
            }
        }
        pipeline.addComponent(c);
    }

    /**
     * 레코드 코드로 갈리지 않는 세부 타입을 SKEY 로 좁힌다.
     * 리듀서(레코드 55)는 동심/편심이 같은 코드로 오고 <b>SKEY 가 유일한 단서</b>다
     * ({@code RC**}=동심 / {@code RE**}=편심).
     */
    private static ComponentType refineType(ComponentType base, String skey) {
        if (skey == null || skey.length() < 2) return base;
        if (base != ComponentType.REDUCER_CONCENTRIC && base != ComponentType.REDUCER_ECCENTRIC) {
            return base;
        }
        return switch (skey.substring(0, 2).toUpperCase(java.util.Locale.ROOT)) {
            case "RC" -> ComponentType.REDUCER_CONCENTRIC;
            case "RE" -> ComponentType.REDUCER_ECCENTRIC;
            default -> base;
        };
    }

    /** PCF 등가 키워드. SKEY 로 좁힌 리듀서 세부 타입이 키워드에도 반영돼야 폴백이 엇갈리지 않는다 */
    private static String keywordFor(int headCode, ComponentType type) {
        return switch (type) {
            case REDUCER_CONCENTRIC -> "REDUCER-CONCENTRIC";
            case REDUCER_ECCENTRIC -> "REDUCER-ECCENTRIC";
            default -> IdfRecordMap.pcfKeywordOf(headCode);
        };
    }

    /** 꺾임·분기를 CENTRE 로 표현해야 하는 부품인지 */
    private static boolean isJunction(ComponentType t) {
        return switch (t) {
            case ELBOW, BEND, TEE, CROSS, OLET -> true;
            default -> false;
        };
    }

    /**
     * 흐름 축을 벗어난 다리를 방향 정보로만 보존한다.
     * 스트레이너의 바스켓 방향처럼 <b>배관이 붙지 않는</b> 다리가 여기 온다.
     *
     * <p>6방위로 떨어지면 {@code SPINDLE-DIRECTION} 에 이름으로 싣는다 —
     * 심볼 배치가 이미 그 키를 읽으므로 별도 배선이 필요 없다.
     * 명시적인 {@code -40} 주기가 있으면 그것을 덮어쓰지 않는다.
     */
    private static void recordOffsetLeg(PipingComponent c, Vec3 hub, Vec3 tip) {
        Vec3 d = tip.minus(hub);
        c.putAttr("IDF-OFFSET-DIRECTION", "%s %s %s".formatted(
                trimNumber(d.x()), trimNumber(d.y()), trimNumber(d.z())));
        Axis6 axis = AxisClassifier.classify(d);
        if (!axis.isSkew() && c.attrs().get("SPINDLE-DIRECTION") == null) {
            c.putAttr("SPINDLE-DIRECTION", axis.name());
        }
    }

    /**
     * 두 반쪽이 한 축으로 이어 붙은 부품인지.
     * 다리가 정확히 둘이고, 공유점에서 서로 <b>반대 방향</b>으로 뻗으면 직선 부품이다.
     * (엘보 35/36 은 90°·45° 로 꺾이므로 여기 걸리지 않는다)
     */
    private static boolean isInline(List<Raw> legs) {
        if (legs.size() != 2) return false;
        Vec3 hub = sharedPoint(legs);
        if (hub == null) return false;
        Vec3 a = (near(legs.get(0).start, hub) ? legs.get(0).end : legs.get(0).start).minus(hub);
        Vec3 b = (near(legs.get(1).start, hub) ? legs.get(1).end : legs.get(1).start).minus(hub);
        if (a.length() < TOLERANCE_MM || b.length() < TOLERANCE_MM) return false;
        // 거의 180° (여유 5°) 면 직선으로 본다
        return a.normalized().dot(b.normalized()) < -Math.cos(Math.toRadians(5));
    }

    /** 직선 부품의 바깥 두 끝. {@code [0].start} 와 {@code [1].end} 가 몸통 전체를 덮도록 방향을 맞춘다 */
    private static Raw[] outerEnds(List<Raw> legs) {
        Raw a = legs.get(0);
        Raw b = legs.get(1);
        // a 의 start 가 b 에 닿아 있으면 a 가 뒤쪽 조각이다 — 순서를 바꾼다
        if (near(a.start, b.start) || near(a.start, b.end)) {
            Raw t = a;
            a = b;
            b = t;
        }
        return new Raw[]{a, b};
    }

    /**
     * 단위 중량({@code field9})을 <b>이 컴포넌트의 총 중량</b>으로 바꿔 싣는다.
     * 파이프는 kg/m 라 길이를 곱해야 하고, 나머지는 그대로 kg/개다.
     *
     * <p>{@code -64} 가 있으면 그 값을 쓴다 — {@code field9} 는 유효 3자리라
     * 100 이상에서 잘린다({@code 225} ↔ {@code 224.98}).
     *
     * <p>길이 압축보다 앞선 파싱 시점에 확정하므로 압축이 발주 수량을 갉아먹지 않는다.
     */
    private void applyWeight(PipingComponent c, Group g) {
        Raw first = g.legs.get(0);
        Double unit = first.unitWeightKg;
        String exact = textOf(g, IdfRecordMap.TEXT_EXACT_WEIGHT);
        if (exact != null) {
            Double parsed = toDouble(exact);
            if (parsed != null) unit = parsed;
            else diag.warn(DiagnosticCodes.IDF_WEIGHT_UNREADABLE, first.lineNo, "value", exact);
        }
        if (unit == null || unit <= 0) return;

        c.putAttr("IDF-UNIT-WEIGHT", trimNumber(unit));
        if (c.type() == ComponentType.PIPE) {
            double metres = first.length() / 1000.0;
            c.setWeight(unit * metres);
        } else {
            c.setWeight(unit);
        }
    }

    /** 그룹에 붙은 주기 중 해당 코드의 첫 값 */
    private static String textOf(Group g, int code) {
        for (Raw r : g.legs) {
            for (Text t : r.texts) if (t.code == code) return t.trimmed();
        }
        return null;
    }

    /**
     * 컴포넌트 주기 텍스트를 붙인다.
     * <b>전역 속성으로 모으면 마지막 것만 남는다</b> — 정답지가 이들이 부품별 주기임을 증명한다.
     */
    private void applyComponentTexts(PipingComponent c, Group g) {
        for (Raw r : g.legs) {
            for (Text t : r.texts) {
                switch (t.code) {
                    // 부품 태그 — 정답지의 BASKET STRAINER / EJ1 콜아웃
                    case IdfRecordMap.TEXT_TAG -> c.putAttr("TAG", t.trimmed());
                    // 밸브 스템 방위. PipingComponent.spindleDirection() 이 읽는 키에 맞춘다
                    case IdfRecordMap.TEXT_SPINDLE_DIRECTION -> c.putAttr("SPINDLE-DIRECTION", t.trimmed());
                    // 보온 — 정답지의 INSUL: H 50MM.
                    // 코퍼스에서 이 주기는 부품 뒤에 오므로 직전 부품에 붙인다.
                    // 다만 보온은 구간 속성이라 "다음 구간부터 바뀜"을 뜻할 여지가 있다(미확정)
                    case IdfRecordMap.TEXT_INSULATION -> c.putAttr("INSULATION", t.trimmed());
                    // 이어지는 다른 도면 — 정답지의 SEE ISO <도면번호>
                    case IdfRecordMap.TEXT_DRAWING_REFERENCE -> c.putAttr("CONNECTION-REFERENCE", t.trimmed());
                    case IdfRecordMap.TEXT_REFERENCE_NAME -> c.putAttr("REFERENCE-NAME", t.trimmed());
                    // 중량은 applyWeight 가 따로 쓴다
                    case IdfRecordMap.TEXT_EXACT_WEIGHT -> { }
                    // 뜻을 확정하지 못한 주기는 위치 이름으로 원문 보존한다
                    default -> c.putAttr("IDF" + t.code, t.trimmed());
                }
            }
        }
    }

    /**
     * 연결처 참조 주기를 종단 컴포넌트로 만든다.
     * {@code END_CONNECTION_PIPELINE} + {@code COORD} 포트라서
     * 기존 {@code Annotator} 가 좌표 태그(E/N/EL)와 연속 표기를 그대로 찍어 준다.
     */
    private void buildReference(RefGroup g) {
        if (g.point == null || g.target == null || near(g.point, g.target)) {
            // 좌표가 없으면 원점에 태그를 찍게 된다 — 지어내지 않고 버리고 남긴다
            diag.warn(DiagnosticCodes.IDF_REFERENCE_INCOMPLETE, g.lineNo);
            return;
        }
        PipingComponent c = new PipingComponent(ComponentType.END_CONNECTION_PIPELINE,
                IdfRecordMap.pcfKeywordOf(IdfRecordMap.REF_POINT));
        c.setSourceIndex(g.lineNo);
        c.putAttr("IDF-RECORD", String.valueOf(IdfRecordMap.REF_POINT));
        if (g.skey != null) c.setSkey(g.skey);
        if (g.trailing != null && !g.trailing.isEmpty()) c.putAttr("IDF-TRAILING", g.trailing);

        for (Text t : g.texts) {
            switch (t.code) {
                // 연결처 이름 — 정답지의 C/5(#11_AIR_INTAKE)
                case IdfRecordMap.TEXT_REFERENCE_NAME -> {
                    c.putAttr("REFERENCE-NAME", t.trimmed());
                    c.putAttr("CONNECTION-REFERENCE", t.trimmed());
                }
                case IdfRecordMap.TEXT_DRAWING_REFERENCE -> c.putAttr("CONNECTION-REFERENCE", t.trimmed());
                default -> c.putAttr("IDF" + t.code, t.trimmed());
            }
        }
        // 참조 대상까지의 방향은 리더 방향으로 쓸 수 있게 원문 보존한다
        c.putAttr("IDF-REFERENCE-TARGET", "%s %s %s".formatted(
                trimNumber(g.target.x()), trimNumber(g.target.y()), trimNumber(g.target.z())));

        c.addPort(new Port(PortKind.COORD, 0, g.point, null, null));
        pipeline.addComponent(c);
    }

    /** 다리들이 공유하는 점 (2개 이상의 다리가 닿는 점) */
    private static Vec3 sharedPoint(List<Raw> legs) {
        List<Vec3> candidates = new ArrayList<>();
        for (Raw r : legs) {
            candidates.add(r.start);
            candidates.add(r.end);
        }
        for (Vec3 p : candidates) {
            int touching = 0;
            for (Raw r : legs) {
                if (near(r.start, p) || near(r.end, p)) touching++;
            }
            if (touching >= 2) return p;
        }
        return null;
    }

    /** hub 기준으로 방향이 가장 반대인 두 tip 의 인덱스 */
    private static int[] mostOpposite(Vec3 hub, List<Vec3> tips) {
        int[] best = {0, 1};
        double bestDot = Double.MAX_VALUE;
        for (int i = 0; i < tips.size(); i++) {
            for (int j = i + 1; j < tips.size(); j++) {
                double d = tips.get(i).minus(hub).normalized().dot(tips.get(j).minus(hub).normalized());
                if (d < bestDot) {
                    bestDot = d;
                    best = new int[]{i, j};
                }
            }
        }
        return best;
    }

    // ─────────────────────────── 레코드 해석 ───────────────────────────

    private static Integer codeOf(String line) {
        String head = line.length() >= 4 ? line.substring(0, 4).strip() : line.strip();
        if (head.isEmpty() || !INTEGER.matcher(head).matches()) return null;
        return Integer.valueOf(head);
    }

    /**
     * 플랜트 원점 레코드 — {@code 300 <E> <N> <EL>} 가 <b>미터</b>로 실린다.
     * 컴포넌트 좌표는 이 기준의 상대값이라, 더해야 도면에 찍을 절대 좌표가 나온다.
     *
     * <p>축 대응은 {@code x=East / y=North / z=Elevation} 이다 — 정답지의
     * {@code E 753727 / N 901310 / EL -3690} 태그와 자리별로 맞춰 확인했다.
     */
    private void readPlantOrigin(String line, int lineNo) {
        String body = line.substring(4);
        int comma = body.indexOf(',');
        String[] head = (comma < 0 ? body : body.substring(0, comma)).trim().split("\\s+");
        if (head.length < 3) {
            diag.error(DiagnosticCodes.BAD_COORDINATE, lineNo, "keyword", "IDF-300", "value", line.strip());
            return;
        }
        try {
            pipeline.setPlantOrigin(new Vec3(
                    Long.parseLong(head[0]) * IdfRecordMap.PLANT_ORIGIN_TO_MM,
                    Long.parseLong(head[1]) * IdfRecordMap.PLANT_ORIGIN_TO_MM,
                    Long.parseLong(head[2]) * IdfRecordMap.PLANT_ORIGIN_TO_MM));
        } catch (NumberFormatException e) {
            diag.error(DiagnosticCodes.BAD_COORDINATE, lineNo, "keyword", "IDF-300", "value", line.strip());
        }
    }

    /**
     * 레이아웃(4자 코드 뒤): {@code x1 y1 z1 x2 y2 z2 bore itemIndex, weight, f10, SKEY, angle trailing}
     *
     * <p><b>7번째 토큰({@code head[6]})이 공칭 보어(mm)</b>다 — 좌표 6개 바로 다음 자리다.
     * <b>콤마 뒤 첫 필드는 단위 중량</b>(파이프 kg/m, 나머지 kg/개)이고,
     * 둘째 필드는 자재표 포함 플래그다.
     */
    private Raw readFields(int code, String line, int lineNo) {
        String body = line.substring(4);
        int comma = body.indexOf(',');
        if (comma < 0) return null;

        String[] head = body.substring(0, comma).trim().split("\\s+");
        if (head.length <= IdfRecordMap.BORE_TOKEN_INDEX) {
            // 보어 자리까지 못 채운 레코드다 — 조용히 넘기면 반지름·BOM 이 통째로 빈다
            diag.error(DiagnosticCodes.BAD_COORDINATE, lineNo, "keyword", "IDF", "value", line.strip());
            return null;
        }
        double[] v = new double[6];
        for (int i = 0; i < 6; i++) {
            try {
                v[i] = Long.parseLong(head[i]) * IdfRecordMap.COORD_TO_MM;
            } catch (NumberFormatException e) {
                diag.error(DiagnosticCodes.BAD_COORDINATE, lineNo, "keyword", "IDF", "value", head[i]);
                return null;
            }
        }
        Double boreMm = readBore(code, head[IdfRecordMap.BORE_TOKEN_INDEX], lineNo);
        Integer itemIndex = head.length >= 8 ? toInt(head[7]) : null;

        String[] tail = body.substring(comma + 1).split(",");
        Double unitWeight = tail.length >= 1 ? toDouble(tail[0]) : null;
        String field10 = tail.length >= 2 ? tail[1].trim() : "";
        String skey = tail.length >= 3 ? tail[2].trim() : "";
        Double angle = null;
        String trailing = "";
        if (tail.length >= 4) {
            String[] t = tail[3].trim().split("\\s+");
            Integer a = t.length > 0 ? toInt(t[0]) : null;
            if (a != null && a != 0) angle = a * IdfRecordMap.ANGLE_SCALE;
            if (t.length > 1) trailing = t[1];
        }
        return new Raw(code, new Vec3(v[0], v[1], v[2]), new Vec3(v[3], v[4], v[5]),
                itemIndex, boreMm, unitWeight, field10,
                skey.isEmpty() ? null : skey, angle, trailing, lineNo);
    }

    /**
     * 보어 토큰을 mm 로 읽는다. IDF 보어는 <b>이미 호칭 mm</b> 라 좌표 스케일(0.01)을 적용하면 안 된다.
     *
     * <p>보어가 없는 레코드({@code 149/151/153} 같은 참조·주기용)는 0 이 정상이므로 조용히 null 을 준다.
     * 반대로 <b>배관 컴포넌트인데</b> 0 이거나 숫자가 아니면 진단으로 남긴다 — 이 값이 비면
     * 3D 반지름과 BOM 사이즈가 조용히 틀어진다.
     */
    private Double readBore(int code, String token, int lineNo) {
        Integer bore = toInt(token);
        boolean isComponent = IdfRecordMap.typeOf(code) != null || IdfRecordMap.continuesComponent(code);
        if (bore != null && bore > 0) return (double) bore;
        if (isComponent) diag.warn(DiagnosticCodes.IDF_BORE_MISSING, lineNo, "value", token.trim());
        return null;
    }

    // ─────────────────────────── 텍스트 블록 ───────────────────────────

    /**
     * 텍스트 레코드를 알맞은 자리에 넣는다.
     * 자재/헤더 코드는 파이프라인으로, 나머지는 <b>직전 컴포넌트</b>의 주기로 간다.
     * {@code -1} 은 앞 레코드의 이어붙임이라 목적지를 바꾸지 않는다.
     */
    private void readText(List<Text> headerTexts, List<Text> sink, int code, String line, int lineNo) {
        // 값은 13자 고정폭 필드다. 길이가 넘치는 문자열은 13자씩 잘려 -1 로 이어지는데
        // 그 경계에 걸린 공백도 데이터다 — trim 하면 "FLG WN, A105," + " S-STD…" 가
        // "FLG WN, A105,S-STD…" 로 붙어 정답지와 어긋난다
        int to = Math.min(line.length(), TEXT_FIELD_TO);
        String payload = TEXT_FIELD_FROM >= to ? "" : line.substring(TEXT_FIELD_FROM, to);
        if (code == IdfRecordMap.TEXT_CONTINUATION) {
            if (lastText != null) lastText.value += payload;
            return;
        }
        if (IdfRecordMap.isHeaderText(code)) {
            add(headerTexts, code, payload);
            return;
        }
        if (sink == headerTexts) {
            // 컴포넌트/참조 레코드를 아직 만나지 않았다.
            // 헤더 블록에는 도면 문자 템플릿(-205 ~ -411)이 잔뜩 오므로 흔한 일이다 —
            // 다만 <b>부품 전용</b> 주기가 여기 오면 레코드를 잘못 읽었다는 뜻이라 알린다
            if (IdfRecordMap.isComponentOnlyText(code)) {
                diag.warn(DiagnosticCodes.IDF_ORPHAN_TEXT, lineNo, "record", code);
            }
            add(headerTexts, code, payload);
            return;
        }
        add(sink, code, payload);
    }

    /** 텍스트를 넣고 {@code -1} 이어붙임 대상으로 기억한다 */
    private void add(List<Text> target, int code, String payload) {
        Text t = new Text(code, payload);
        target.add(t);
        lastText = t;
    }

    /**
     * 파이프라인 수준 텍스트를 적용한다.
     *
     * <p><b>라인 번호는 {@code -41} 이다.</b> 예전에는 {@code -30} 을 썼는데 그건
     * <i>이웃 도면</i>을 가리키는 참조라서, 코퍼스에서 라인 번호 자리에 남의 도면 이름이 들어갔다.
     * ({@code 11lca02br001001.idf} → {@code R2IPP-SCT-11LCA01-BR001-001})
     * 게다가 16개 중 9개에는 {@code -30} 이 없어 라인 번호가 아예 비었다.
     */
    private void applyHeaderTexts(List<Text> texts) {
        for (Text t : texts) {
            String v = t.trimmed();
            switch (t.code) {
                case IdfRecordMap.TEXT_ITEM_CODE -> itemCodes.add(v);
                case IdfRecordMap.TEXT_DESCRIPTION -> descriptions.add(v);
                case IdfRecordMap.TEXT_LINE_NUMBER -> {
                    // "[]79QCD01-BR022-01" 처럼 대괄호 접두가 붙는다
                    if (pipeline.lineNumber() == null) {
                        pipeline.setLineNumber(v.replaceFirst("^\\[]", ""));
                    }
                }
                case IdfRecordMap.TEXT_SPEC -> {
                    if (pipeline.pipingSpec() == null) pipeline.setPipingSpec(v);
                }
                case IdfRecordMap.TEXT_SYSTEM -> {
                    if (pipeline.area() == null) pipeline.setArea(v);
                }
                // 도면 번호·발행일·라인 기본 보온은 이름을 붙여 보존한다
                case IdfRecordMap.TEXT_DRAWING_NUMBER -> pipeline.putAttr("DRAWING-NUMBER", v);
                case IdfRecordMap.TEXT_DATE -> pipeline.putAttr("ISSUE-DATE", v);
                case IdfRecordMap.TEXT_INSULATION -> pipeline.putAttr("INSULATION", v);
                case IdfRecordMap.TEXT_DRAWING_REFERENCE -> pipeline.putAttr("DRAWING-REFERENCE", v);
                default -> pipeline.putAttr("IDF" + t.code, v);
            }
        }
        for (int i = 0; i < itemCodes.size(); i++) {
            MaterialItem m = pipeline.material(itemCodes.get(i));
            if (i < descriptions.size()) m.setDescription(descriptions.get(i));
        }
    }

    /**
     * 그룹의 자재 순번을 고른다.
     *
     * <p><b>머리 조각의 순번을 그대로 믿으면 안 된다.</b> 올렛(40/41/42)은 머리와 꼬리가
     * 엉뚱하게 {@code 1}(= 첫 자재, 보통 배관)을 싣고 <b>분기 조각(41)만</b> 제 순번을 갖는다.
     * {@code 11lca11br001001} 에서 올렛의 0.73kg 이 배관 줄에 더해져
     * ISOGEN 자재표(701.9kg)보다 0.7kg 많아지는 것으로 드러났다.
     *
     * <p>그래서 <b>SKEY 를 가진 조각</b>의 순번을 먼저 쓴다 — SKEY 가 실제 부품을 식별하므로
     * 그 조각이 그 부품의 자재를 가리킨다. (올렛은 41 의 {@code SKSW},
     * 티는 45 의 {@code TEBW}, 엘보는 35 의 {@code ELBW} 가 여기 걸린다.)
     * SKEY 가 없는 배관 같은 부품은 순번이 실린 첫 조각으로 물러난다.
     */
    private static Integer materialIndexOf(Group g) {
        for (Raw r : g.legs) {
            if (r.skey != null && r.itemIndex != null && r.itemIndex > 0) return r.itemIndex;
        }
        for (Raw r : g.legs) {
            if (r.itemIndex != null && r.itemIndex > 0) return r.itemIndex;
        }
        return null;
    }

    /** 자재 순번(1-base)으로 품목 코드/설명을 붙인다 */
    private void linkMaterial(PipingComponent c, Integer idx) {
        if (idx == null || idx < 1 || idx > itemCodes.size()) return;
        c.setItemCode(itemCodes.get(idx - 1));
        if (idx - 1 < descriptions.size()) c.setItemDescription(descriptions.get(idx - 1));
    }

    private static boolean near(Vec3 a, Vec3 b) {
        return a.distanceTo(b) <= TOLERANCE_MM;
    }

    private static Integer toInt(String s) {
        try {
            return Integer.valueOf(s.trim());
        } catch (NumberFormatException e) {
            return null;
        }
    }

    private static Double toDouble(String s) {
        try {
            return Double.valueOf(s.trim());
        } catch (NumberFormatException | NullPointerException e) {
            return null;
        }
    }

    /** 정수면 소수점을 떼고 쓴다 — 원문 보존 속성이 "225.0" 처럼 보이지 않게 */
    private static String trimNumber(double v) {
        return v == Math.rint(v) ? String.valueOf((long) v) : String.valueOf(v);
    }
}
