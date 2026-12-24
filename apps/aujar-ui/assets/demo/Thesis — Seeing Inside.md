=== page | Outline | pinned
*How medicine learned to look into the body without opening it.*

1. Shadows: [[X-Rays]]
2. Slices: computed tomography
3. Echoes and spins: [[Sound and Magnets]]
4. What is still not seen

## Question

Did seeing more change what was *done*, or first only what was *known*?

> [!WARNING]
> Chapter 2 needs numbers on dose. See [[Chapters]].

=== table | Chapters
Chapter,Status,Words,Due,Needs
Introduction,Done,2100,2026-09-15,
Shadows,Draft,6400,2026-10-30,Pictures
Slices,Draft,3900,2026-12-10,Numbers on dose
Echoes and Spins,To do,800,2027-01-31,
What Is Not Seen,To do,0,2027-03-15,Interviews

=== page | X-Rays
Wilhelm Röntgen saw a screen glow on 8 November 1895. Weeks later he sent out a picture of his wife's hand.

Rays get weaker with the depth $x$ they went through:

$$
I = I_0 e^{-\mu x}
$$

Bone has a larger $\mu$ than muscle, and so it throws a shadow. Half is left after $x = \ln 2 / \mu$.

A slice needs many shadows from all around. Each of them is a sum along a line:

$$
p(\theta, s) = \int_L \mu(x, y) \, dl
$$

Godfrey Hounsfield's scanner made the first picture of a patient's brain in 1971.

=== page | Sound and Magnets
**Ultrasound** measures how long an echo takes. In soft tissue sound goes about $c = 1540$ m/s:

$$
d = \frac{c \, t}{2}
$$

An echo after 65 microseconds comes from a depth of 5 cm.

**MRI** listens to hydrogen. Its nuclei turn at a rate that depends on the field:

$$
f = \frac{\gamma}{2\pi} B, \qquad \frac{\gamma}{2\pi} \approx 42.58 \text{ MHz/T}
$$

In a scanner with 1.5 tesla that is 63.9 MHz, close to the lower end of FM radio.
