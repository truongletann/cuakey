//! P0 baseline audit: replay English + dev + finance vocabulary directly through `Word`
//! (without applying `ENGLISH` restore overrides) to count exact complete & prefix collisions.
//!
//! Run: `cargo test -p cua-core --release p0_collision_audit -- --ignored --nocapture`

use std::collections::BTreeSet;

use crate::chars::{self, TONE_NONE};
use crate::syllable::{self, Letter};
use crate::word::Word;

fn valid_display(s: &str) -> bool {
    let mut tone = TONE_NONE;
    let mut letters = Vec::new();
    for c in s.chars() {
        let Some((base, mark, t, _)) = chars::decompose(c) else {
            return false;
        };
        if t != TONE_NONE {
            tone = t;
        }
        letters.push(Letter { base, mark });
    }
    syllable::valid_complete(&letters, tone)
}

/// Curated P0 English + Software Dev + Finance vocabulary (~1,150 lowercase ASCII words)
/// for measuring actual collision & prefix-flicker rates against the current `Word` rules.
const CORPUS: &str = "\
a able about above accept access account across act action active actual add address admin \
advance after again against age agent agree ahead aim air alert algorithm alias align all \
allow almost alone along already also alter always am among amount an analysis anchor and \
angle angry animal another answer any api app append apply approach approve april area arg \
args arm around arrange array arrive arrow art article as ascii ask aspect assert asset \
assign assist assume async at attach attack attempt attend auth author auto available \
average avoid await awake award aware away \
back backend backup bad bag balance ban band bank bar base basic batch be bear beat \
because become bed before begin behind being believe bell belong below bench benchmark \
benefit best bet better between beyond bias big bill bin binary bind bit black blame \
blank block blog blood blow blue board body bold bond book bool boolean boost boot border \
born borrow boss both bottom bound box branch brand bread break bridge brief bright bring \
broad broken broker brother brown browser bucket budget buffer bug build bulk bump bundle \
burn burst bus business busy but buy byte bytes \
cache call calm came camera camp can cancel candidate cap capacity capital capture car \
card care career carry case cash cast cat catch category cause cell center central \
century certain chain chair challenge chance change channel chapter char charge chart \
chase chat cheap check checkmate chest chief child choice choose chrome chunk circle city \
claim class clean clear cli click client cliff climb clip clock clone close cloud club \
cluster cmd code codec coding coffee coin cold collect college color column com combine \
come comfort command comment commit common compact company compare compile complete \
complex compose compute concat concept concern conclude concrete condition config confirm \
conflict connect console const constant construct consult consumer contact contain \
content context continue contract contrast control convert cookie cool copy core corner \
correct cost could count counter country couple course court cover cow cpu crash crate \
create credit crew crime crisis critical cron crop cross crowd crucial crude cry crypto \
css ctrl cup current cursor curve custom customer cut cycle \
dad daily damage danger dark dart data database date daughter day dead deal dealer dean \
dear death debit debt debug decade decay decide decision deck declare decode decorate \
decrease deep default defeat defend defer define degree delay delete deliver delta demand \
demo deny depend deploy depth derive describe design desire desk desktop detail detect \
dev develop device dialog dict diff differ digital digit dim dimension direct dir disable \
discard discover discuss disk dispatch display distance distinct distribute district \
divide div do doc docs doctor document dog dollar domain domestic done donor door dot \
double doubt down download draft drag draw dream dress drift drill drink drive driver \
drop drug dry dual due dump during dust duty dynamic \
each eager ear early earn earth ease east easy eat echo edge edit editor effect effort \
egg eight either elastic elder elect element elevate eleven else email embed emit empty \
enable encode end endpoint enemy energy enforce engine english enhance enjoy enough \
ensure enter entire entry enum env environment equal equip equity era err error escape \
especially essay essence establish estate estimate etf euro eval evaluate even evening \
event ever every evidence exact exam example exceed excel except exchange excite exclude \
exec execute exercise exist exit expand expect expense experience expert explain explicit \
explore export expose express extend extension extent extra extract extreme eye \
face fact factor factory fail failure fair faith fall false fame family famous fan fancy \
far fare farm fast fat fatal father fault favor favorite fear feature fed federal fee \
feed feedback feel fellow female fence fetch few fiber field fifteen fifth fifty fight \
figure file fill film filter final finance financial find fine finger finish fire firm \
first fiscal fish fit five fix flag flame flash flat flavor flee flesh flight flip float \
flood floor flow flower fluid flush fly focus fog fold folk follow font food fool foot \
for force forecast foreign forest forever forget fork form formal format former formula \
forth fortune forty forum forward found founder four fourth frame framework free freedom \
freeze french fresh friday friend from front frost fruit fuel full fun func function fund \
funny fur furniture further future \
gain galaxy gallery game gap garage garden gas gate gateway gather gauge gave gear gen \
gender gene general generate generic genius genre gentle get ghost giant gift girl git \
github give given glad glance glass global globe gloom glory glove go goal god gold golf \
good goods google govern grab grace grade grain grand grant graph grasp grass grateful \
grave gray great green greet grey grid grief grip grocery gross ground group grow growth \
guard guess guest guide guild guilt guitar gun guy \
habit hack had hair half hall halt hand handle hang happen happy harbor hard hardware \
harm hat hate have he head header heal health heap hear heart heat heaven heavy hedge \
height held hell hello help hence her here hero hex hi hidden hide high higher highlight \
hill him hint hip hire his history hit hold holder hole holiday home honest honey honor \
hook hope horizon horn horror horse hospital host hot hotel hour house how however html \
http hub huge human humor hundred hung hunger hunt hurry hurt husband hybrid \
i icon id idea ideal identify idle ie if ignore ill illegal image imagine immediate \
impact impl implement imply import impose impossible impress improve in inbox inch \
incident include income increase indeed index indicate indoor induce industry infant \
infer info inform initial inject inline inner input insert inside inspect install \
instance instant instead instinct institute instruct instrument insure int integer \
integrate integrity intel intend intense intent interact interest interface internal \
internet interpret interval into intro introduce invalid invent invest invite involve io \
ip iron is island isolate issue it item its itself \
jacket jail jam january jar java jazz jeans jet job join joint joke journal journey joy \
js json judge judgment juice july jump june junior jury just justice justify \
keep kernel key keyboard kick kid kill kind king kingdom kiss kit kitchen knee knew \
knife knock know knowledge known \
lab label labor lack ladder lady lake lamp land landing landscape lane language lap \
laptop large laser last late later latest latin latter laugh launch law lawn lawyer lay \
layer layout lazy lead leader leaf league lean leap learn lease least leather leave \
lecture led left leg legacy legal legend leisure lemon len length lens lense less lesson \
let letter level lever lex liability liberal liberty library license lid lie life lift \
light like likely limb limit line linear link linux lion lip liquid list listen lit \
literal literature little live load loan lobby local locate lock log logic login logo \
long look loop loose lord lose loss lost lot loud love low lower loyal luck lucky \
luggage lunch lung luxury \
machine macro mad made magic mail main maintain major make maker male mall mama man \
manage manager manner manual many map march margin mark market marry mask mass master \
match mate material math matrix matter max maximum may maya maybe mayor me meal mean \
meaning meant measure meat mechanism media medical medicine medium meet meeting melt \
member memo memory men mental mention menu merchant mere merge merit mess message \
metal meter method metric micro middle midnight might migrate mild mile military milk \
mill million mind mine minimal minimum minister minor minority minus minute miracle \
mirror miss mission mistake mix mixed mixture mobile mode model moderate modern modify \
module mom moment monday money monitor monkey mono month mood moon moral more morning \
mortgage most mostly mother motion motive motor mount mountain mouse mouth move movie \
mow much mud multiple multiply murder muscle museum music must mut mutual my myself \
mystery myth \
nail naked name nana narrow nation native natural nature navigate near nearby nearly neat \
necessary neck need negative neglect negotiate neighbor neither nerve nest net network \
neutral never nevertheless new news next nice night nine no noble nobody nod node noise \
nominal none noon nor norm normal north nose not note nothing notice notify notion noun \
novel november now nowhere npm nuclear null number numeric numerous nurse nut \
oak obey object oblige observe obtain obvious occasion occupy occur ocean october odd \
odds of off offer office officer official offline offset often oil ok okay old olive \
omit on once one ongoing online only onto open operate opinion opponent opportunity \
oppose opposite opt option or orange orbit order ordinary organ organic organize origin \
original other otherwise ought our ours out outcome outdoor outer outline output outside \
outstanding oval oven over overall overcome overflow overhead overlap overlook overnight \
override oversee owe own owner \
pace pack package packet pad page paid pain paint pair palace pale palm pan panel panic \
pant paper par parade parent park part partial particle particular partly partner party \
pass passage passenger passion passive past paste pat patch patent path patience patient \
pattern pause pay payment peace peak peanut pear peasant peer pen penalty pencil pending \
penny people per perceive percent perfect perform perhaps period permanent permission \
permit persist person personal persuade pet phase phone photo phrase physical piano \
pick picture pie piece pig pile pill pilot pin pine pink pint pioneer pipe pit pitch \
pity pixel pizza place plain plan plane planet plant plastic plate platform play player \
please pleasure plenty plot plug plugin plus pocket pod poem poet point poison poke \
polar pole police policy polish polite political poll pollute pond pool poor pop popular \
population porch pork port portable portal portion portrait pose position positive \
possess possible post pot potato potential pound pour powder power practical practice \
praise pray prayer preach precede precise predict prefer prefix pregnant premise premium \
prepare presence present preserve president press pressure presume pretend pretty \
prevail prevent previous price pride priest primary prime primitive prince princess \
principal principle print prior priority prison privacy private prize pro probable \
probably probe problem proceed process produce product profession profile profit program \
progress project promise promote prompt proof proper property proportion proposal \
propose prospect protect protein protest proud prove provide province provision proxy \
pub public publish pull pulse pump punch punish pupil purchase pure purple purpose purse \
pursue push put puzzle python \
qualify quality quantity quarter queen query quest question queue quick quiet quit \
quite quote \
rabbit race racial rack radar radio rage raid rail rain raise rally ram ran ranch random \
range rank rapid rare rarely rat rate rather ratio raw ray reach react reaction read \
reader ready real reality realize really realm rear reason rebel recall receipt receive \
recent reckon recognize recommend record recover recruit red reduce ref refer reference \
reflect reform refresh refuse regard regime region register regret regular regulate \
reject relate relation relative relax release relevant reliable relief religion rely \
remain remark remedy remember remind remote remove render rent repair repeat replace \
reply report represent republic request require rescue research resemble reserve \
resident resign resist resolve resort resource respect respond response rest restaurant \
restore restrict result resume retail retain retire retreat return reveal revenue \
reverse review revise revive revolt reward rhythm rib rice rich rid ride rider ridge \
rifle right rigid ring riot rip ripe rise risk rival river road roar roast rob robot \
rock rocket rod role roll roman romance roof room root rope rose rot rotate rough round \
route routine row royal rub rubber rubbish rude rug ruin rule ruler run runner rural \
rush rust \
sacred sad safe safety said sail saint sake salad salary sale salt same sample sanction \
sand sandwich satellite satisfy saturday sauce save saving saw say scale scan scandal \
scarce scare scatter scene schedule schema scheme scholar school science scope score \
scout scrap scratch scream screen script scroll scrub sea seal search season seat \
second secret section sector secure security see seed seek seem seen segment seize \
seldom select self sell senate send senior sense sensitive sentence separate september \
sequence series serious servant serve server service session set setting settle seven \
several severe sew sex shade shadow shaft shake shall shallow shame shape share sharp \
shave she shed sheep sheer sheet shelf shell shelter shift shine ship shirt shock shoe \
shoot shop shore short shot should shoulder shout show shower shrink shut shy sibling \
sick side siege sigh sight sign signal signature silence silent silk silly silver \
similar simple simply sin since sing single sink sir sister sit site situation six size \
sketch ski skill skin skip skirt sky slam slap slash slave sleep sleeve slice slide \
slight slim slip slope slot slow small smart smash smell smile smoke smooth snap snatch \
sneak sniff snow so soak soap soar soccer social society sock soda soft software soil \
solar sold soldier sole solid solo solve some somebody somehow someone something \
sometimes somewhat somewhere son song soon sorry sort soul sound soup sour source south \
sow space span spare spark speak speaker special species specific specify specimen \
speech speed spell spend spent sphere spice spider spill spin spine spirit spit spite \
splash split spoil spoke sponsor spoon sport spot spouse spray spread spring spy sql \
squad square squeeze stab stable stack stadium staff stage stain stair stake stale stall \
stamp stand standard star stare start starve state static station statistic statue \
status stay steady steak steal steam steel steep steer stem step stereo stern stick \
stiff still sting stink stir stock stomach stone stool stoop stop storage store storm \
story stove str straight strain strand strange stranger strap strategy straw stream \
street strength stress stretch strict stride strike string strip stripe strive stroke \
strong struct structure struggle stuck student studio study stuff stumble stupid style \
subject submit subscribe subsequent substance subtle succeed success such suck sudden \
suffer sufficient sugar suggest suit suite sum summary summer summit sun sunday sunny \
super superior superuser supply support suppose supreme sure surface surge surgeon \
surgery surplus surprise surround survey survive suspect suspend sustain swallow swamp \
swan swap swarm swear sweat sweep sweet swell swept swift swim swing switch sword \
symbol symptom sync syntax system \
tab table tablet tackle tag tail tailor take tale talent talk tall tame tank tap tape \
target tariff task taste tax taxi tea teach teacher team tear tech technical technique \
technology tee teen teeth telegram telephone telescope tell temp temper temperature \
temple temporary tempt ten tenant tend tendency tender tennis tense tent tenth term \
terminal terms terrible territory terror test text texture than thank that the theater \
their them theme then theory therapy there therefore thermal these they thick thief \
thigh thin thing think third thirst thirteen thirty this thorn thorough those though \
thought thousand thread threat three threshold threw thrift thrill thrive throat throne \
through throw thrust thumb thunder thursday thus tick ticket tide tidy tie tier tiger \
tight tile till tilt timber time tin tiny tip tire tired tissue title to toast tobacco \
today toe together toilet token told tolerate toll tomato tomorrow ton tone tongue \
tonight too took tool tooth top topic torch torn torrent toss total touch tough tour \
tourist toward towel tower town tow toxic toy trace track tract trade trader tradition \
traffic tragedy trail train trait transfer transform transit translate transmit \
transparent transport trap trash trauma travel tray tread treasure treat treaty tree \
trek tremble tremendous trend trial tribe trick trigger trim trip triumph trivial troop \
trophy tropical trouble trough truck true truly trump trunk trust truth try tube tuck \
tuesday tug tulip tumble tuna tune tunnel turkey turn turtle twelve twenty twice twin \
twist two type typical \
ugly ultimate umbrella unable uncle under undergo underlie understand undertake undo \
unfair unfold unhappy uniform union unique unit unite unity universe university unjust \
unknown unless unlike unlikely unload unlock unpack unpleasant until unusual up update \
upgrade uphold upon upper upright upset upside upstairs upward urban urge urgent us \
usage usb usd use used useful user usual usually utility utilize utter \
vacant vacation vacuum vague valid valley valuable value valve van vanish vapor var \
variable variant variation variety various vary vast vault vector vegetable vehicle \
veil vein velocity velvet vendor venture venue verb verbal verdict verify version \
versus vertical very vessel veteran veto via viable vibrant vice victim victory video \
view viewer vigor village villain vine vinegar violate violence violent violet violin \
virtual virtue virus visa visible vision visit visitor visual vital vivid vocal voice \
void volatile volcano volt volume voluntary volunteer vote voter vow vowel voyage \
wade wage wagon waist wait waiter wake walk wall wallet wander want war ward warehouse \
warm warn warrant warrior wash waste watch water watt wave wax way we weak wealth \
weapon wear weary weather weave web wedding wedge wednesday weed week weekend weekly \
weigh weight weird welcome weld welfare well went were west western wet whale what \
whatever wheat wheel when whenever where whereas wherever whether which while whip \
whisper whistle white who whoever whole whom whose why wide widespread widow width \
wife wild wildlife will willing win wind window wine wing wink winner winter wipe wire \
wisdom wise wish wit witch with withdraw within without witness wizard wolf woman \
wonder wood wooden wool word work worker workflow world worm worn worry worse worship \
worst worth worthy would wound wrap wrath wreck wrist write writer wrong wrote \
xauusd xml xor \
yacht yard yarn yawn year yearly yell yellow yes yesterday yet yield yoga yolk you young \
your yours yourself youth youtube \
zeal zebra zero zest zig zip zone zoo zoom";

#[test]
#[ignore]
fn p0_collision_audit() {
    let words: BTreeSet<&str> = CORPUS.split_whitespace().collect();
    let mut non_conflicting = 0usize;
    let mut prefix_only: Vec<(&str, String)> = Vec::new();
    let mut complete: Vec<(&str, String)> = Vec::new();
    let mut literal_undo: Vec<(&str, String)> = Vec::new();
    let mut invalid_diacritic: Vec<(&str, String)> = Vec::new();
    let mut prefix_keys: BTreeSet<(String, String)> = BTreeSet::new();

    for &w in &words {
        let mut word = Word::new();
        let mut first_flicker: Option<String> = None;
        for (idx, c) in w.chars().enumerate() {
            word.push(c);
            let disp = word.display();
            let raw_so_far = &w[..idx + 1];
            if idx + 1 < w.len() && disp != raw_so_far {
                if first_flicker.is_none() {
                    first_flicker = Some(format!("{raw_so_far}->{disp}"));
                }
                prefix_keys.insert((raw_so_far.to_string(), disp));
            }
        }
        let final_disp = word.display();
        if final_disp != w {
            if valid_display(&final_disp) {
                complete.push((w, final_disp));
            } else if final_disp.is_ascii() {
                literal_undo.push((w, final_disp));
            } else {
                invalid_diacritic.push((w, final_disp));
            }
        } else if let Some(fl) = first_flicker {
            prefix_only.push((w, fl));
        } else {
            non_conflicting += 1;
        }
    }

    println!("=== P0 COLLISION AUDIT (strict Word rules, no ENGLISH list) ===");
    println!("Total unique corpus words : {}", words.len());
    println!("Non-conflicting           : {non_conflicting}");
    println!("Prefix-only collisions    : {}", prefix_only.len());
    println!("Distinct flickering pfx   : {}", prefix_keys.len());
    println!("Complete collisions (VI)  : {}", complete.len());
    println!("Literal/Undo collisions   : {}", literal_undo.len());
    println!("Invalid diacritic (struct): {}", invalid_diacritic.len());

    println!("\n--- Complete collisions ({}) ---", complete.len());
    for (w, d) in &complete {
        println!("  {w:<12} -> {d}");
    }
    println!("\n--- Literal/Undo collisions ({}) ---", literal_undo.len());
    for (w, d) in &literal_undo {
        println!("  {w:<12} -> {d}");
    }
    println!(
        "\n--- Invalid diacritic structural ({}) ---",
        invalid_diacritic.len()
    );
    for (w, d) in &invalid_diacritic {
        println!("  {w:<12} -> {d}");
    }
    println!(
        "\n--- Sample prefix-only flickers (first 30 of {}) ---",
        prefix_only.len()
    );
    for (w, fl) in prefix_only.iter().take(30) {
        println!("  {w:<14} ({fl})");
    }
}
