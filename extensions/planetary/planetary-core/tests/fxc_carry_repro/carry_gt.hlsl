ByteAddressBuffer xs : register(t0);
RWByteAddressBuffer out_ : register(u1);

[numthreads(64, 1, 1)]
void carry_gt(uint3 gid_1 : SV_DispatchThreadID)
{
    uint _e4 = asuint(xs.Load(gid_1.x*4));
    uint a = (_e4 + 1u);
    out_.Store(gid_1.x*4, asuint(((a > 2159379434u) ? 1u : 0u)));
    return;
}
