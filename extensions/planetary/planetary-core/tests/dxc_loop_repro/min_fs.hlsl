struct FragmentInput_fs_min {
    float4 p_1 : SV_Position;
};

float4 fs_min(FragmentInput_fs_min fragmentinput_fs_min) : SV_Target0
{
    float4 p = fragmentinput_fs_min.p_1;
    float acc = 0.0;
    int k = int(0);

    uint2 loop_bound = uint2(4294967295u, 4294967295u);
    bool loop_init = true;
    while(true) {
        if (all(loop_bound == uint2(0u, 0u))) { break; }
        loop_bound -= uint2(loop_bound.y == 0u, 1u);
        if (!loop_init) {
            int _e12 = k;
            k = asint(asuint(_e12) + asuint(int(1)));
        }
        loop_init = false;
        int _e5 = k;
        if ((_e5 < int(8))) {
        } else {
            break;
        }
        {
            float _e8 = acc;
            int _e9 = k;
            acc = (_e8 + float(_e9));
        }
    }
    float _e15 = acc;
    return float4(_e15, 0.0, 0.0, 1.0);
}
