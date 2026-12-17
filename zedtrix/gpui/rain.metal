#include <metal_stdlib>
using namespace metal;

// One instanced strip per cell. Letter trails are separate instances so
// crossing a row boundary never requires re-rasterizing a glyph.
struct RainVertex {
    float4 position [[position]];
    float2 uv;
    float2 delta;
    float4 color [[flat]];
    float4 glow [[flat]];
    float4 clip [[flat]];
    float4 extent [[flat]];
};
static uint scramble(uint n) {
    n += 12345u;
    n = (n ^ (n >> 16)) * 0x7feb352du;
    n = (n ^ (n >> 15)) * 0x846ca68bu;
    return n ^ (n >> 16);
}
static float noise01(uint n) { return float(scramble(n) >> 8) / 16777216.f; }
static float ease(float t) { t = saturate(t); return t*t*(3.f-2.f*t); }
static float cycle(float t, float period) { return t-floor(t/period)*period; }
static RainVertex hidden_cell() {
    RainVertex v = {};
    v.position = float4(2,2,0,1);
    return v;
}

vertex RainVertex rain_vertex(
    uint vid [[vertex_id]], uint instance [[instance_id]],
    constant int2 &viewport [[buffer(0)]],
    constant float4 *u [[buffer(3)]],
    device const float4 *data [[buffer(4)]],
    device const float4 *metrics [[buffer(5)]],
    device const float *mask [[buffer(6)]]) {
    const uint cols=uint(u[2].x), rows=uint(u[2].y), letters=uint(u[2].z);
    const float scale=u[4].x, dx=u[4].y, dy=u[4].z, strength=u[4].w;
    const float dt=u[0].w, dim=u[5].w, flip=u[5].x+dt*u[5].y;
    const bool busy=u[7].z>0;
    const float bloom=busy ? 0.f : u[7].y;
    const uint cells=cols*(rows+1);
    // The first 256 floats store the alphabet and language accents. Rows,
    // columns and names are float4-aligned. Cell pairs occupy the tail so
    // an odd number of cells never misaligns the next record.
    const uint rowBase=64, colBase=rowBase+3*rows, nameBase=colBase+4*cols;
    device const float *alphabet=reinterpret_cast<device const float *>(data);
    device const float2 *coverage=reinterpret_cast<device const float2 *>(data+nameBase+3*letters);
    constant float4 *palette=u+16;
    float2 center;
    uint glyph=0;
    float4 ink=0;
    float glow=0.f;
    bool isName=false;
    if (instance<cells) {
        const uint col=instance%cols;
        const int k=int(instance/cols)-1;
        const uint row=uint(max(k,0));
        const uint slot=row*cols+col;
        const uint next=min(uint(k+1),rows-1)*cols+col;
        const float4 a=data[colBase+col*4], b=data[colBase+col*4+1];
        const float4 c=data[colBase+col*4+2], d=data[colBase+col*4+3];
        const float4 style=data[rowBase+row*3], edge=data[rowBase+row*3+1], flags=data[rowBase+row*3+2];
        const float shift=a.z+dt*b.y;
        const float offset=fract(shift), pos=float(k)+offset;
        const float protection=max(mask[slot],mask[next]*ease(offset*2.f));
        const float delta=float(col)-edge.x;
        const float outside=mix(style.y,1.f,edge.x>0 ? ease(delta/18.f) : 0.f);
        const float focus=mix(outside,style.x,protection);
        const float2 cell=coverage[slot];
        const float fade=(1.f-protection*dim)*ease((c.z-pos)/5.f)*(1.f-cell.x*0.985f)*strength*focus;
        if (fade<0.012f) return hidden_cell();
        center=float2((float(col)+0.5f)*dx,(pos+0.5f)*dy);
        const uint seed=col*7727u+412u;
        // The CPU splits integrated displacement into a bit-preserved integer
        // and a fractional offset so very slow rain survives long sessions.
        const uint id=seed+(uint(k)-as_type<uint>(a.w)-uint(floor(shift)))*8191u;
        const float grain=noise01(id);
        const float flicker=flip*(1.1f+noise01(id+1u)*3.85f)+grain*231.f;
        const uint code=scramble(id+uint(flicker)*483u);
        glyph=uint(alphabet[code%uint(u[6].x)]);
        if (grain>0.83f && u[6].y>0) glyph=uint(alphabet[192+code%uint(u[6].y)]);
        const float z=cycle(a.y+dt*b.x-pos,a.x), power=b.z;
        const float tail=0.53f*exp(-z/(0.41f*b.w))+0.47f*(1.f-ease((z-0.9f)/b.w));
        const float bright=max(0.f,1.f-abs(z-0.65f)*1.42f);
        float level=u[7].x*(0.012f+0.082f*grain)+power*tail*(0.62f+0.52f*grain);
        if (fract(flicker)<0.065f) level*=1.26f;
        if (cell.y>0.f && k>=0) { glyph=uint(cell.y); level+=power*0.21f; }
        const float streak=c.x+dt*d.y-pos;
        const float shower=streak>=0 && streak<10 ? (1.f-ease(streak*0.1f))*u[11].y : 0.f;
        const float peak=bright*power*u[7].w+shower*(1.f-ease(streak/1.6f));
        level+=peak*0.92f+shower*(0.15f+0.40f*grain);
        float ripple=0.f;
        if (u[8].z>=0) {
            float age=(u[8].z+dt)/1.22f;
            float diff=distance(center,u[8].xy)-age*(1.6f-0.6f*age)*480.f;
            ripple=(1.f-ease(abs(diff)/34.f)+0.32f*(1.f-ease(abs(diff+65.f)/27.f)))*(1.f-ease(age))*0.95f;
        }
        float contour=edge.y>0 && delta>=0 && delta<7 ?
            (1.f-ease(abs(delta-edge.y)/2.3f))*(0.14f+0.37f*tail+0.35f*bright) : 0.f;
        float accent=edge.z>=0 && delta>=0 && delta<18 ?
            (1.f-ease(abs(delta-edge.z-3.f)/2.3f))*(1.f-edge.z/14.f) : 0.f;
        bool beacon=flags.x>0 && (cols-col<=2 || (edge.x>0 && abs(delta-3.f)<1.4f));
        float wake=c.y*(1.f-ease(abs(u[10].x+dt*355.f-center.y)/92.f));
        float trace=style.z*(1.f-ease(abs(delta-8.f)/19.f));
        level+=ripple*(0.26f+grain*0.7f)+contour+accent*0.58f+trace+wake*0.75f+style.w*(0.18f+grain*0.64f);
        float flare=0.f;
        if (d.w>0.f && !busy) {
            float age=d.z+dt;
            if(age>=0.f && age<1.12f) {
                float gap=abs(abs(pos-d.w+1.f)-age*16.f);
                flare=(1.f-ease(gap/2.4f))*(1.f-ease(age/1.12f));
                level+=flare*.91f;
            }
        }
        if (beacon) level=max(level,u[11].x);
        if (fade*level < (busy ? 0.050f : 0.024f)) return hidden_cell();
        uint tone=uint(c.w);
        if (flare>.34f) ink=palette[tone+8];
        else if (accent>0.48f) ink=palette[27u+min(uint(edge.w),4u)];
        else if (ripple>0.47f || wake>0.43f || style.w>0.53f || trace>0.25f) ink=palette[tone+8];
        else ink=palette[tone+(peak>0.19f ? 4 : level>0.8f ? 3 : level>0.4f ? 2 : level>0.15f ? 1 : 0)];
        if (beacon || (d.x>0 && bright>0.23f)) {
            ink=(beacon?flags.x:d.x)==2 ? float4(1,.514,.514,1) : float4(1,.812,.478,1);
            level=max(level,0.68f);
        }
        ink.a=fade*min(1.f,level);
        if (peak>0.18f) glow=fade*peak*bloom*(u[7].w>1 && peak>0.62f ? .73f : .51f);
    } else {
        const uint index=(instance-cells)/7, part=(instance-cells)%7;
        const float4 text=data[nameBase+index*3], path=data[nameBase+index*3+1], life=data[nameBase+index*3+2];
        const uint col=uint(text.x), j=uint(text.z);
        // Echoes use real seconds even when the ordinary name clock is slowed.
        const bool echo=life.z>=2.f;
        const float elapsed=echo ? dt : dt*u[5].z;
        const float age=path.y+elapsed, remaining=path.z-age;
        if (age<0 || remaining<=0 || col>=cols) return hidden_cell();
        const float travel=max(age-.42f,0.f)*path.w, f=fract(travel);
        float row=path.x+floor(travel)+.24f*f+.76f*ease((f-.23f)/.77f);
        if(row>=rows) return hidden_cell();
        const float on=life.x+elapsed, off=life.y-elapsed, progress=min(on,off);
        const uint seed=(col+1)*107u+uint(text.w)*739u;
        float intensity=0.f;
        if (part==0) {
            if (progress<0) return hidden_cell();
            isName=true;
            glyph=progress<.39f ? 48u+scramble(seed+uint(age*20.f))%10u : 192u+uint(text.y);
            float heat=1.f-ease((progress-.4f)/.5f);
            float pulse=1.f-ease(abs(age*5.8f-9.f-float(j))/2.f);
            uint tone=life.z>=4.f ? 8 : life.z==3.f ? 4 : life.z>0.f ? 6 : 5;
            ink=palette[heat>.52f || pulse>.5f ? 4 : tone];
            float reveal=u[9].z>=1 ? 1.f : ease((u[9].z-.12f-row/float(rows)*.44f)/.36f);
            intensity=ease(progress/.18f)*reveal*(echo ? u[12].x : life.z>0 ? 1.29f : .92f+.15f*noise01(uint(life.w)))*(j>=uint(text.w) ? .81f : 1.f);
            if (j%2==0) glow=bloom*(.28f+heat*.32f+pulse*.09f);
            if (progress<.4f) intensity*=.79f+.21f*sin(age*22.f+float(j));
        } else if (part<=3) {
            if (busy || u[9].x==0 || off>=.71f) return hidden_cell();
            uint n=part-1;
            float descent=(.71f-off)*(4.1f+5.8f*noise01(seed+89u));
            if(descent-float(n)<.9f) return hidden_cell();
            row+=descent-float(n);
            glyph=uint(alphabet[scramble(seed+uint((age+u[9].w-path.y)*13.f)+n*481u)%uint(u[6].x)]);
            intensity=ease(descent*.7f)*ease(remaining*2.2f)*(.89f-float(n)*.24f);
            ink=palette[n==0 ? 6 : 2];
        } else {
            if (busy || u[9].y==0 || on<-.06f || on>=.55f) return hidden_cell();
            uint n=part-4;
            float amount=ease((on+.06f)/.61f);
            float lift=(1.f-amount)*(2.5f+noise01(seed+25u)*3.8f)+float(n);
            if(lift<.47f) return hidden_cell();
            row-=lift;
            uint code=scramble(uint(life.w)+j*71u+uint(age*19.f)+341u*n);
            glyph=n==0 ? 48u+code%10u : uint(alphabet[code%uint(u[6].x)]);
            intensity=min(amount,1.f-amount)*2.f*(1.f-float(n)*.34f);
            ink=palette[n==0 ? 4 : 2];
        }
        if(row<0 || row>=rows) return hidden_cell();
        float cover=mask[min(uint(round(row)),rows-1)*cols+col];
        float4 style=data[rowBase+3u*uint(row)];
        ink.a=strength*intensity*(1.f-dim*cover)*mix(style.y,style.x,cover);
        glow*=ink.a;
        center=float2((float(col)+.5f)*dx,(row+.5f)*dy);
    }
    if(ink.a<.012f || glyph>=384u) return hidden_cell();
    float4 rect=metrics[glyph];
    if(rect.z<=0 || rect.w<=0) return hidden_cell();
    ink.a=saturate(ink.a);
    float2 size=rect.zw;
    float2 at=u[0].xy+center*scale;
    float2 origin=float2(round(at.x+rect.x),at.y+rect.y);
    if(glow<.028f) glow=0.f;
    float2 corner=float2(float(vid&1u),float((vid>>1u)&1u));
    float pad=glow>0.f ? dy*scale*.78f : 1.f;
    float2 position=origin-pad+corner*(size+2.f*pad);
    float tile=u[0].z/20.f;
    float2 texel=position-origin+float2(glyph%20,glyph/20)*tile+1.f;
    float2 uv=texel/u[0].z;
    float2 delta=(position-at)/(float2(isName?1.3f:1.f,1.f)*dy*scale);
    float2 screen=position/float2(viewport)*float2(2,-2)+float2(-1,1);
    return RainVertex{float4(screen,0,1),uv,delta,ink,float4(palette[7].rgb,glow),u[1],float4(origin-.5f,origin+size+.5f)};
}
fragment float4 rain_fragment(RainVertex in [[stage_in]],texture2d<float> atlas [[texture(0)]]) {
    if(any(in.position.xy<in.clip.xy) || any(in.position.xy>=in.clip.zw)) discard_fragment();
    constexpr sampler filter(mag_filter::linear,min_filter::linear,address::clamp_to_zero);
    // A glow extends outside the atlas cell. Clip ink in screen coordinates
    // before sampling so neighboring glyphs cannot bleed into the halo.
    float glyph=all(in.position.xy>=in.extent.xy) && all(in.position.xy<=in.extent.zw) ? atlas.sample(filter,in.uv).r : 0.f;
    float alpha=in.color.a*glyph;
    float glow=in.glow.a*.22f*exp(-dot(in.delta,in.delta)*2.2f)*(1.f-alpha);
    float combined=alpha+glow;
    return float4((in.color.rgb*alpha+in.glow.rgb*glow)/max(.0001f,combined),combined);
}
