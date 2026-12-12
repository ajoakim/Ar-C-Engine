ByteAddressBuffer xs : register(t0);
RWByteAddressBuffer out_ : register(u1);

[numthreads(64, 1, 1)]
void carry_lt(uint3 gid : SV_DispatchThreadID)
{
    uint _e4 = asuint(xs.Load(gid.x*4));
    uint a = (_e4 + 1u);
    uint lo = (a + 2135587861u);
    out_.Store(gid.x*4, asuint(((lo < a) ? 1u : 0u)));
    return;
}

