// IdfRecordMap.java — IDF(PDS) 레코드 코드 ↔ 컴포넌트 대응. 정식 스펙이 없어 실샘플 역공학으로 만든 표
package co.atools.isoflow.engine.parser;

import co.atools.isoflow.engine.model.ComponentType;

import java.util.Map;
import java.util.Set;

/**
 * <b>이 표는 추정이다.</b> Alias/Intergraph 의 IDF 공개 스펙을 구하지 못해
 * {@code AViewer/IDF} 실샘플 2건에서 역공학했다. 새 샘플이 생기면 반드시 재검증할 것.
 *
 * <p>PCF 와 결정적으로 다른 점: <b>꺾이는 부품이 다리별로 쪼개져 있다.</b>
 * 엘보는 35/36 두 레코드, 티는 45/46/47 세 레코드다.
 * 파서가 이들을 하나의 컴포넌트로 합쳐야 PCF 와 같은 IR 이 나온다.
 */
public final class IdfRecordMap {

    /** 좌표 단위 — 실측으로 확정한 값. 값 / 100 = mm */
    public static final double COORD_TO_MM = 0.01;

    /**
     * 컴포넌트 레코드의 <b>보어 컬럼 위치</b> — 4자 코드 뒤 토큰 기준 0-base 인덱스.
     * 좌표 6개 바로 다음 자리이고 값은 <b>이미 호칭 mm</b> 다(환산 없음).
     *
     * <p>SCT_EDW 실 코퍼스 12개 라인(컴포넌트 레코드 1280건) 전수에서
     * 이 컬럼 값이 전부 정수이고 대응 {@code .prt} 리포트의 SIZE 컬럼에 그대로 등장한다.
     * 예: 500X300 리듀싱 티는 런 조각(45/47)이 500, 분기 조각(46)이 300.
     *
     * <p><b>콤마 뒤 필드는 보어가 아니다.</b> 그 자리는 전 코퍼스에서 {@code 0 / 10000 /
     * 1110000 / 1010000} 네 값뿐이고 포트 수와도 무관하다(엘보 35 가 10000 과 1110000 을 둘 다 가진다).
     * "2포트 10000, 3포트 1110000 이라 비트마스크로 보인다"던 예전 서술은 잘못된 컬럼을 본 결과다.
     * 정체가 확정될 때까지 {@code IDF-FIELD-9 / IDF-FIELD-10} 속성에 원문만 보존한다.
     */
    public static final int BORE_TOKEN_INDEX = 6;

    /** 각도 단위 — PCF 와 같은 1/100 도 */
    public static final double ANGLE_SCALE = 0.01;

    /** 레코드 300 의 좌표 단위 — 미터로 실려 오므로 mm 로 올린다 */
    public static final double PLANT_ORIGIN_TO_MM = 1000.0;

    /** 플랜트 원점 레코드 — {@code 300 <E> <N> <EL>} (미터) */
    public static final int PLANT_ORIGIN = 300;

    /**
     * {@code field10} 이 이 값이면 <b>인접 도면 소속</b>이라 자재표에서 뺀다.
     *
     * <p>SCT_EDW 코퍼스 전수에서 이 필드는 {@code 0}(용접·주기) / {@code 10000}(정상) /
     * {@code 1110000} 세 값뿐이다. {@code 11lca01br001001} 의 400DN 배관은
     * {@code 10000} 3개(합 1.543m)와 {@code 1110000} 2개(합 0.662m)로 나뉘는데
     * ISOGEN 자재표는 <b>1.6 M</b> — {@code 1110000} 이 빠진 값이다.
     */
    public static final String FIELD10_OTHER_DRAWING = "1110000";

    private IdfRecordMap() {
    }

    /** 단일 레코드로 끝나는 컴포넌트 */
    private static final Map<Integer, ComponentType> SINGLE = Map.ofEntries(
            Map.entry(100, ComponentType.PIPE),
            Map.entry(105, ComponentType.FLANGE),
            // 107 = FLBL(블라인드 플랜지). ComponentType 에 별도 값이 없어 FLANGE 로 두고
            // 심볼은 SKEY(FLBL → FLANGE_BL)가 가른다
            Map.entry(107, ComponentType.FLANGE),
            Map.entry(110, ComponentType.GASKET),
            Map.entry(115, ComponentType.BOLT),
            Map.entry(120, ComponentType.WELD),
            Map.entry(125, ComponentType.CAP),
            Map.entry(130, ComponentType.VALVE),
            Map.entry(132, ComponentType.TRAP),
            // 55 = REBW(리듀서). 동심/편심은 레코드로 구분되지 않아 SKEY 로 가른다 —
            // RC**=동심 / RE**=편심 이므로 기본은 동심으로 두고 SkeyTable 이 덮어쓴다
            Map.entry(55, ComponentType.REDUCER_CONCENTRIC));

    /** 여러 레코드가 모여 하나가 되는 컴포넌트 — 첫 코드 → 타입 */
    private static final Map<Integer, ComponentType> MULTI_HEAD = Map.ofEntries(
            Map.entry(35, ComponentType.ELBOW),
            Map.entry(30, ComponentType.BEND),
            Map.entry(45, ComponentType.TEE),
            Map.entry(50, ComponentType.CROSS),
            Map.entry(40, ComponentType.OLET),
            Map.entry(70, ComponentType.TEE),     // teed elbow
            Map.entry(80, ComponentType.VALVE),   // 3-way
            // 90+93 — 두 반쪽이 이어 붙은 밸브/계기. 코퍼스 SKEY 는 CVFL(제어밸브)·OP(오리피스)·RABW(안전밸브)
            Map.entry(90, ComponentType.VALVE),
            // 95+96 — 두 반쪽이 이어 붙은 신축이음. SKEY EXFL/ZZFL
            Map.entry(95, ComponentType.MISC_COMPONENT),
            // 136+137 — 스트레이너. 머리 뒤에 꼬리 조각이 둘 붙는다
            Map.entry(136, ComponentType.FILTER));

    /** 이어지는 조각 코드 → 그룹 머리 코드 (Map.of 는 10쌍까지라 ofEntries 를 쓴다) */
    private static final Map<Integer, Integer> MULTI_TAIL = Map.ofEntries(
            Map.entry(36, 35),
            Map.entry(31, 30),
            Map.entry(46, 45), Map.entry(47, 45),
            Map.entry(51, 50), Map.entry(52, 50), Map.entry(53, 50),
            Map.entry(41, 40), Map.entry(42, 40),
            Map.entry(71, 70), Map.entry(72, 70),
            Map.entry(81, 80), Map.entry(82, 80),
            Map.entry(93, 90),
            Map.entry(96, 95),
            Map.entry(137, 136));

    /**
     * 연결처 참조 주기 3인방 — 컴포넌트가 아니다.
     * {@code 149}(REFD, 참조점) + {@code 151}(참조 대상까지의 벡터) + {@code 153}(VST*, 표기 종류)
     * 가 한 벌로 오고 뒤에 {@code -37} 로 대상 이름이 붙는다.
     */
    public static final int REF_POINT = 149;
    public static final int REF_VECTOR = 151;
    public static final int REF_LABEL = 153;

    private static final Set<Integer> REFERENCE_GROUP = Set.of(REF_POINT, REF_VECTOR, REF_LABEL);

    /**
     * 컴포넌트가 아니라 파일 제어용인 코드.
     *
     * <p><b>{@code 0} 은 여기 없다.</b> 코퍼스에서 {@code 0} 은 두 용도로 쓰인다 —
     * 좌표가 전부 0 인 것(36건)은 제어용이지만, 좌표가 실린 3건은
     * {@code FIFL} 스트레이너의 바스켓 방향이다. 좌표로 갈라야 하므로
     * {@link #isControlZero(boolean)} 로 판정한다.
     */
    private static final Set<Integer> CONTROL = Set.of(301, 999, PLANT_ORIGIN);

    public static boolean isControl(int code) {
        return CONTROL.contains(code);
    }

    /** 연결처 참조 주기 레코드인지 — 컴포넌트로 만들면 UNKNOWN 이 세 개 생긴다 */
    public static boolean isReferenceGroup(int code) {
        return REFERENCE_GROUP.contains(code);
    }

    /**
     * 좌표가 전부 0 인 {@code 0} 레코드만 제어용이다.
     * 좌표가 실린 {@code 0} 은 직전 컴포넌트의 <b>추가 다리</b>(스트레이너 바스켓 방향 등)다.
     */
    public static boolean isControlZero(boolean allZero) {
        return allZero;
    }

    /** 이 코드로 새 컴포넌트가 시작하는지 */
    public static boolean startsComponent(int code) {
        return SINGLE.containsKey(code) || MULTI_HEAD.containsKey(code);
    }

    /** 이 코드가 직전 컴포넌트의 이어지는 조각인지 */
    public static boolean continuesComponent(int code) {
        return MULTI_TAIL.containsKey(code);
    }

    /** 이어지는 조각이 속한 그룹의 머리 코드 */
    public static Integer headOf(int code) {
        return MULTI_TAIL.get(code);
    }

    /** 코드에 대응하는 컴포넌트 타입. 모르면 null */
    public static ComponentType typeOf(int code) {
        ComponentType t = SINGLE.get(code);
        if (t != null) return t;
        return MULTI_HEAD.get(code);
    }

    /**
     * 레코드 코드 → <b>PCF 등가 키워드</b>.
     *
     * <p>이게 필요한 이유: 하류가 {@code PipingComponent.rawKeyword()} 를 PCF 키워드로 읽는다.
     * {@code skey-table.json} 의 {@code notRendered}(가스켓·볼트처럼 형상을 그리지 않는 타입)
     * 판정과 SKEY 조회 실패 시 {@code fallbackByPcfType} 폴백이 모두 이 값으로 걸린다.
     * {@code "IDF-110"} 을 넘기면 어느 쪽도 걸리지 않아 <b>가스켓이 심볼로 그려지고</b>
     * SKEY 를 못 찾은 부품이 형상 없이 사라진다.
     *
     * <p>레코드 코드 자체는 {@code IDF-RECORD} 속성에 남으므로 출처를 잃지 않는다.
     */
    private static final Map<Integer, String> PCF_KEYWORD = Map.ofEntries(
            Map.entry(100, "PIPE"),
            Map.entry(105, "FLANGE"),
            Map.entry(107, "FLANGE-BLIND"),
            Map.entry(110, "GASKET"),
            Map.entry(115, "BOLT"),
            Map.entry(120, "WELD"),
            Map.entry(125, "CAP"),
            Map.entry(130, "VALVE"),
            Map.entry(132, "TRAP"),
            Map.entry(55, "REDUCER-CONCENTRIC"),
            Map.entry(35, "ELBOW"),
            Map.entry(30, "BEND"),
            Map.entry(45, "TEE"),
            Map.entry(50, "CROSS"),
            Map.entry(40, "OLET"),
            Map.entry(70, "TEE"),
            Map.entry(80, "VALVE-3WAY"),
            Map.entry(90, "VALVE"),
            Map.entry(95, "MISC-COMPONENT"),
            Map.entry(136, "FILTER"),
            Map.entry(REF_POINT, "END-CONNECTION-PIPELINE"));

    /** PCF 등가 키워드. 모르는 코드는 원문을 알 수 있게 {@code IDF-<코드>} 로 남긴다 */
    public static String pcfKeywordOf(int code) {
        return PCF_KEYWORD.getOrDefault(code, "IDF-" + code);
    }

    // ─────────────────────────── 텍스트 레코드 ───────────────────────────
    //
    // 뜻은 ISOGEN 정답지(docs/IDF/**/*.json)의 문자 요소와 대조해 확정했다.
    // 근거는 docs/plans/IDF_대조검증_수행목록.md 에 표로 정리해 두었다.

    /** 자재 품목 코드 */
    public static final int TEXT_ITEM_CODE = -20;
    /** 자재 설명 */
    public static final int TEXT_DESCRIPTION = -21;
    /** 부품 태그 — 정답지의 {@code BASKET STRAINER} / {@code EJ1} 콜아웃 */
    public static final int TEXT_TAG = -22;
    /**
     * 참조(연속) 도면 번호 — <b>이 라인의 번호가 아니다.</b>
     * {@code 11lca02br001001.idf} 의 값이 {@code R2IPP-SCT-11LCA01-BR001-001} 로
     * 이웃 도면을 가리키고, 정답지에도 {@code SEE ISO} 와 함께 그렇게 찍힌다.
     */
    public static final int TEXT_DRAWING_REFERENCE = -30;
    /** 도면 번호 — 정답지 표제란 대제목 */
    public static final int TEXT_DRAWING_NUMBER = -6;
    /** 시스템/구역 코드 */
    public static final int TEXT_SYSTEM = -7;
    /** 배관 스펙 — 정답지 태그 {@code 11LCA02-BR001-400-HB1-N} 의 {@code HB1} */
    public static final int TEXT_SPEC = -11;
    /** 발행일 */
    public static final int TEXT_DATE = -14;
    /**
     * 보온 코드. 헤더 위치에 오면 라인 기본값({@code N}), 컴포넌트 뒤에 오면 그 부품의 값이다.
     * 정답지의 {@code INSUL:} + {@code H 50MM} 주기가 후자다.
     */
    public static final int TEXT_INSULATION = -15;
    /**
     * <b>라인 번호.</b> 정답지 태그 {@code 11LCA02-BR001-400-HB1-N} 의 앞부분과 일치한다.
     * 예전에는 {@link #TEXT_DRAWING_REFERENCE}(-30)를 라인 번호로 썼는데,
     * 그건 이웃 도면 이름이고 코퍼스 16개 중 9개에는 아예 없다.
     */
    public static final int TEXT_LINE_NUMBER = -41;
    /** 연결처 이름 — 정답지의 {@code C/5(#11_AIR_INTAKE)}. 참조 주기 3인방 뒤에 붙는다 */
    public static final int TEXT_REFERENCE_NAME = -37;
    /**
     * 밸브 스템/조작부가 향하는 방위 ({@code UP} / {@code SOUTH} …).
     * 정답지에 {@code STEM UP} 으로 찍힌다.
     */
    public static final int TEXT_SPINDLE_DIRECTION = -40;
    /**
     * 정밀 단위 중량(kg). {@code field9} 는 유효 3자리라 100 이상에서 잘리고
     * ({@code 225}↔{@code 224.98}, {@code 192}↔{@code 191.87}) 이 레코드가 원값을 싣는다.
     */
    public static final int TEXT_EXACT_WEIGHT = -64;
    /** 앞 레코드의 이어붙임 */
    public static final int TEXT_CONTINUATION = -1;

    /**
     * 컴포넌트에 귀속시키지 않고 파이프라인 헤더로 취급하는 텍스트 코드.
     * 이 밖의 음수 코드는 <b>직전 컴포넌트</b>의 주기다 — 전역 속성으로 뭉개면 마지막 것만 남는다.
     */
    private static final Set<Integer> HEADER_TEXT = Set.of(
            TEXT_ITEM_CODE, TEXT_DESCRIPTION, TEXT_DRAWING_NUMBER, TEXT_SYSTEM,
            TEXT_SPEC, TEXT_DATE, TEXT_LINE_NUMBER);

    public static boolean isHeaderText(int code) {
        return HEADER_TEXT.contains(code);
    }

    /**
     * <b>부품에만</b> 붙는 주기 코드. 컴포넌트 레코드보다 앞에서 나오면 레코드를 잘못 읽은 것이다.
     *
     * <p>{@code -15}(보온)와 {@code -30}(참조 도면)은 헤더에도 라인 기본값으로 오므로 제외한다.
     */
    private static final Set<Integer> COMPONENT_ONLY_TEXT = Set.of(
            TEXT_TAG, TEXT_SPINDLE_DIRECTION, TEXT_EXACT_WEIGHT, TEXT_REFERENCE_NAME);

    public static boolean isComponentOnlyText(int code) {
        return COMPONENT_ONLY_TEXT.contains(code);
    }
}
