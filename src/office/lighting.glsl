in vec3 tint;
in vec3 location;
in float emissive;
uniform float day;
uniform float opacity;
uniform sampler2D shadows;
out vec4 outputColor;

float pool(vec2 offset) {
    return exp(-dot(offset,offset) * 0.095);
}

void main(){
    vec2 p=location.xz;
    vec3 rgb=tint;
    if (emissive<0.5){
        bool interior=all(greaterThanEqual(p,vec2(-0.15))) && all(lessThanEqual(p,vec2(60.15,24.15)));
        if (interior) {
            vec2 lamp;
            if(p.y<10.0){
                float x=p.x<16.?8.:p.x<27.?21.5:p.x<40.?33.5:p.x<50.?45.:55.;
                lamp=vec2(x,5.);
            } else if(p.y<13.) {
                lamp=vec2(floor(p.x/10.)*10.+5.,11.5);
            } else {
                float x=p.x<9.?4.5:p.x<22.?15.5:p.x<32.?27.:p.x<42.?37.:p.x<52.?47.:56.;
                lamp=vec2(x,18.5);
            }
            float glow=pool(p-lamp);
            rgb*=mix(vec3(1.16,1.08,1.01),vec3(1.0),day);
            rgb+=vec3(0.22,0.16,0.10)*glow*(1.-day)*smoothstep(0.0,0.30,tint.r);
        }else if (location.y<0.26) {
            float x=mod(p.x-1.0,15.)-7.5;
            rgb+=vec3(0.19,0.135,0.085)*pool(vec2(x,p.y-30.7))*(1.0-day);
        }
    }
    if (location.y<0.34) {
        vec2 uv=(p+vec2(34.,20.))/vec2(128.,64.);
        if(all(greaterThan(uv,vec2(0.))) && all(lessThan(uv,vec2(1.)))) {
            float shadow=texture(shadows,uv).r;
            rgb*=1.0-shadow*mix(0.7,1.,day);
        }
    }
    outputColor=vec4(rgb,opacity);
}
